//! A serde `Deserializer` over `serde_json::Value` that accepts what System.Text.Json web defaults accept:
//!
//! * property names match case-insensitively (the last of several spellings wins);
//! * numbers may be sent as JSON strings (`"10"`, `JsonNumberHandling.AllowReadingFromString`);
//! * enums (serde-derived ones; [`crate::string_enum!`] types do it themselves) match names case-insensitively
//!   or by ordinal; unknown properties are ignored.
//!
//! Errors carry the STJ-style JSON path of the failing value (`$.templates[0].templateId`), which
//! [`super::JsonBody`] uses as the `ValidationProblemDetails` key.

use std::fmt;

use serde::de::value::BorrowedStrDeserializer;
use serde::de::{self, DeserializeOwned, DeserializeSeed, IntoDeserializer, MapAccess, SeqAccess, Visitor};
use serde_json::Value;

/// A conversion failure at a JSON path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    path: Option<String>,
    message: String,
}

impl Error {
    /// The STJ path of the value that failed (`$` for the root).
    pub fn path(&self) -> &str {
        self.path.as_deref().unwrap_or("$")
    }

    fn at(mut self, path: &str) -> Self {
        if self.path.is_none() {
            self.path = Some(path.to_owned());
        }
        self
    }

    fn convert(clr_type: &str, path: &str) -> Self {
        Self {
            path: Some(path.to_owned()),
            message: format!("The JSON value could not be converted to {clr_type}."),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}. Path: {}.", self.message.trim_end_matches('.'), self.path())
    }
}

impl std::error::Error for Error {}

impl de::Error for Error {
    fn custom<T: fmt::Display>(msg: T) -> Self {
        Self {
            path: None,
            message: msg.to_string(),
        }
    }
}

/// Deserializes `T` from an already parsed JSON value with System.Text.Json web-default leniency.
pub fn from_value<T: DeserializeOwned>(value: &Value) -> Result<T, Error> {
    T::deserialize(ValueDeserializer {
        value,
        path: "$".to_owned(),
    })
}

/// Parses and deserializes bytes with the same leniency (used for Employee API responses).
pub fn from_slice<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, Error> {
    let value: Value = serde_json::from_slice(bytes).map_err(|e| Error {
        path: None,
        message: e.to_string(),
    })?;
    from_value(&value)
}

struct ValueDeserializer<'a> {
    value: &'a Value,
    path: String,
}

impl ValueDeserializer<'_> {
    fn number_as_i64(&self) -> Option<i64> {
        match self.value {
            Value::Number(n) => n.as_i64(),
            Value::String(s) => s.parse().ok(),
            _ => None,
        }
    }

    fn number_as_u64(&self) -> Option<u64> {
        match self.value {
            Value::Number(n) => n.as_u64(),
            Value::String(s) => s.parse().ok(),
            _ => None,
        }
    }

    fn number_as_f64(&self) -> Option<f64> {
        match self.value {
            Value::Number(n) => n.as_f64(),
            Value::String(s) => s.parse().ok().filter(|f: &f64| f.is_finite()),
            _ => None,
        }
    }

    fn fail(&self, clr_type: &str) -> Error {
        Error::convert(clr_type, &self.path)
    }
}

macro_rules! signed {
    ($($method:ident $visit:ident $ty:ty => $clr:literal;)*) => {$(
        fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
            match self.number_as_i64().and_then(|n| <$ty>::try_from(n).ok()) {
                Some(n) => visitor.$visit(n),
                None => Err(self.fail($clr)),
            }
        }
    )*};
}

macro_rules! unsigned {
    ($($method:ident $visit:ident $ty:ty => $clr:literal;)*) => {$(
        fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
            match self.number_as_u64().and_then(|n| <$ty>::try_from(n).ok()) {
                Some(n) => visitor.$visit(n),
                None => Err(self.fail($clr)),
            }
        }
    )*};
}

impl<'de> de::Deserializer<'de> for ValueDeserializer<'de> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.value {
            Value::Null => visitor.visit_unit(),
            Value::Bool(b) => visitor.visit_bool(*b),
            Value::Number(n) => match (n.as_u64(), n.as_i64(), n.as_f64()) {
                (Some(u), _, _) => visitor.visit_u64(u),
                (_, Some(i), _) => visitor.visit_i64(i),
                (_, _, Some(f)) => visitor.visit_f64(f),
                _ => Err(self.fail("System.Double")),
            },
            Value::String(s) => visitor.visit_borrowed_str(s),
            Value::Array(items) => visitor.visit_seq(Seq::new(items, &self.path)),
            Value::Object(map) => visitor.visit_map(Map::new(map, &self.path, None)),
        }
    }

    signed! {
        deserialize_i8 visit_i8 i8 => "System.SByte";
        deserialize_i16 visit_i16 i16 => "System.Int16";
        deserialize_i32 visit_i32 i32 => "System.Int32";
        deserialize_i64 visit_i64 i64 => "System.Int64";
    }

    unsigned! {
        deserialize_u8 visit_u8 u8 => "System.Byte";
        deserialize_u16 visit_u16 u16 => "System.UInt16";
        deserialize_u32 visit_u32 u32 => "System.UInt32";
        deserialize_u64 visit_u64 u64 => "System.UInt64";
    }

    fn deserialize_f32<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.number_as_f64() {
            #[allow(clippy::cast_possible_truncation)]
            Some(f) => visitor.visit_f32(f as f32),
            None => Err(self.fail("System.Single")),
        }
    }

    fn deserialize_f64<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.number_as_f64() {
            Some(f) => visitor.visit_f64(f),
            None => Err(self.fail("System.Double")),
        }
    }

    fn deserialize_bool<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.value {
            Value::Bool(b) => visitor.visit_bool(*b),
            _ => Err(self.fail("System.Boolean")),
        }
    }

    fn deserialize_char<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.deserialize_str(visitor)
    }

    fn deserialize_str<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.value {
            Value::String(s) => visitor.visit_borrowed_str(s).map_err(|e: Error| e.at(&self.path)),
            _ => Err(self.fail("System.String")),
        }
    }

    fn deserialize_string<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        // STJ reads `null` into a .NET `string` without error and `[Required]` reports it; an empty string does the same.
        if self.value.is_null() {
            return visitor.visit_borrowed_str("");
        }
        self.deserialize_str(visitor)
    }

    fn deserialize_bytes<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.deserialize_any(visitor)
    }

    fn deserialize_byte_buf<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.deserialize_any(visitor)
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.value {
            Value::Null => visitor.visit_none(),
            _ => visitor.visit_some(self),
        }
    }

    fn deserialize_unit<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_unit()
    }

    fn deserialize_unit_struct<V: Visitor<'de>>(self, _name: &'static str, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_unit()
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(self, _name: &'static str, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.value {
            Value::Array(items) => visitor.visit_seq(Seq::new(items, &self.path)),
            _ => Err(self.fail("System.Collections.Generic.List")),
        }
    }

    fn deserialize_tuple<V: Visitor<'de>>(self, _len: usize, visitor: V) -> Result<V::Value, Error> {
        self.deserialize_seq(visitor)
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _len: usize,
        visitor: V,
    ) -> Result<V::Value, Error> {
        self.deserialize_seq(visitor)
    }

    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.value {
            Value::Object(map) => visitor.visit_map(Map::new(map, &self.path, None)),
            _ => Err(self.fail("System.Collections.Generic.Dictionary")),
        }
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        match self.value {
            Value::Object(map) => visitor.visit_map(Map::new(map, &self.path, Some(fields))),
            _ => Err(self.fail(name)),
        }
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        name: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        let variant = match self.value {
            Value::String(s) => variants.iter().find(|v| v.eq_ignore_ascii_case(s.trim())).copied(),
            Value::Number(n) => n
                .as_u64()
                .and_then(|i| usize::try_from(i).ok())
                .and_then(|i| variants.get(i).copied()),
            _ => None,
        };
        match variant {
            Some(v) => {
                let variant: de::value::StrDeserializer<'_, Error> = v.into_deserializer();
                visitor.visit_enum(variant).map_err(|e| e.at(&self.path))
            }
            None => Err(self.fail(name)),
        }
    }

    fn deserialize_identifier<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.deserialize_str(visitor)
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_unit()
    }
}

struct Seq<'a> {
    items: std::slice::Iter<'a, Value>,
    index: usize,
    path: String,
}

impl<'a> Seq<'a> {
    fn new(items: &'a [Value], path: &str) -> Self {
        Self {
            items: items.iter(),
            index: 0,
            path: path.to_owned(),
        }
    }
}

impl<'de> SeqAccess<'de> for Seq<'de> {
    type Error = Error;

    fn next_element_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<Option<T::Value>, Error> {
        let Some(value) = self.items.next() else {
            return Ok(None);
        };
        let path = format!("{}[{}]", self.path, self.index);
        self.index += 1;
        seed.deserialize(ValueDeserializer {
            value,
            path: path.clone(),
        })
        .map(Some)
        .map_err(|e| e.at(&path))
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.items.len())
    }
}

/// Object entries with their keys mapped onto the struct's field names (case-insensitive, last one wins).
struct Map<'a> {
    entries: std::vec::IntoIter<(&'a str, &'a str, &'a Value)>,
    pending: Option<(&'a str, &'a Value)>,
    path: String,
}

impl<'a> Map<'a> {
    fn new(map: &'a serde_json::Map<String, Value>, path: &str, fields: Option<&'static [&'static str]>) -> Self {
        let mut entries: Vec<(&'a str, &'a str, &'a Value)> = Vec::with_capacity(map.len());
        for (key, value) in map {
            let canonical: &'a str = fields
                .and_then(|f| {
                    f.iter()
                        .find(|f| **f == key.as_str())
                        .or_else(|| f.iter().find(|f| f.eq_ignore_ascii_case(key)))
                })
                .copied()
                .unwrap_or(key.as_str());
            entries.retain(|(c, _, _)| *c != canonical);
            entries.push((canonical, key.as_str(), value));
        }
        Self {
            entries: entries.into_iter(),
            pending: None,
            path: path.to_owned(),
        }
    }
}

impl<'de> MapAccess<'de> for Map<'de> {
    type Error = Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>, Error> {
        let Some((canonical, original, value)) = self.entries.next() else {
            return Ok(None);
        };
        self.pending = Some((original, value));
        seed.deserialize(BorrowedStrDeserializer::new(canonical)).map(Some)
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, Error> {
        let (key, value) = self
            .pending
            .take()
            .ok_or_else(|| de::Error::custom("value requested before key"))?;
        let path = format!("{}.{key}", self.path);
        seed.deserialize(ValueDeserializer {
            value,
            path: path.clone(),
        })
        .map_err(|e| e.at(&path))
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.entries.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, serde::Deserialize, Default)]
    #[serde(default, rename_all = "camelCase")]
    struct Request {
        within_period: Option<String>,
        points: i32,
        templates: Option<Vec<Item>>,
    }

    #[derive(Debug, serde::Deserialize, Default)]
    #[serde(default, rename_all = "camelCase")]
    struct Item {
        template_id: i32,
    }

    #[test]
    fn accepts_what_system_text_json_accepts() {
        let value = serde_json::json!({"WITHINPERIOD": "x", "points": "10", "unknown": 1});
        let r: Request = from_value(&value).unwrap();
        assert_eq!(r.within_period.as_deref(), Some("x"));
        assert_eq!(r.points, 10);
    }

    #[test]
    fn null_reads_as_an_empty_string_like_a_dotnet_string_property() {
        #[derive(serde::Deserialize, Debug)]
        #[serde(rename_all = "camelCase")]
        struct Request {
            full_name: String,
            position: Option<String>,
        }
        let request: Request = from_value(&serde_json::json!({ "fullName": null, "position": null })).unwrap();
        assert_eq!(request.full_name, "");
        assert_eq!(request.position, None);
        assert!(
            from_value::<i32>(&serde_json::json!(null)).is_err(),
            "value types still reject null, as in STJ"
        );
    }

    #[test]
    fn reports_the_json_path_of_a_bad_value() {
        let value = serde_json::json!({"templates": [{"templateId": "a"}]});
        let e = from_value::<Request>(&value).unwrap_err();
        assert_eq!(e.path(), "$.templates[0].templateId");
        assert_eq!(
            e.to_string(),
            "The JSON value could not be converted to System.Int32. Path: $.templates[0].templateId."
        );
    }
}
