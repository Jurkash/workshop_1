//! [`crate::string_enum!`]: C# enums stored as strings (`HasConversion<string>()`) and sent as strings
//! (`JsonStringEnumConverter`).

/// Why a string is not a member of an enum; decides the ASP.NET model-binding message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ParseEnumError {
    /// Neither a member name nor a number: "The value 'x' is not valid."
    #[error("not a member name")]
    Invalid,
    /// A number that is no member: "The value '7' is invalid."
    #[error("not a defined member number")]
    Undefined,
}

/// Defines a C#-compatible string enum.
///
/// The generated type: serializes as the member name; deserializes from the name in any case or from the
/// member number (System.Text.Json `JsonStringEnumConverter`); `FromStr` follows MVC query binding; `Default`
/// is the first member (C# `default(T)`); `sqlx` encodes/decodes it as text, and `Vec<T>` as `text[]`.
/// Bind it in `sqlx::query!` with `.as_str()`; read it with `col AS "col: Type"`.
///
/// ```
/// leohr_core::string_enum! {
///     /// Promotion lifecycle.
///     pub enum PromotionStatus { InProgress, Ready, Sent }
/// }
/// assert_eq!(PromotionStatus::Ready.as_str(), "Ready");
/// assert_eq!("ready".parse::<PromotionStatus>(), Ok(PromotionStatus::Ready));
/// ```
///
/// The C# type name used in JSON error messages defaults to `LeoHR.Server.Models.Entities.LeoHr.<Name>`;
/// override it with `clr = "LeoHR.Server.Shared.EditMode";` as the first token.
#[macro_export]
macro_rules! string_enum {
    (
        $(#[$meta:meta])*
        $vis:vis enum $name:ident { $($(#[$vmeta:meta])* $variant:ident),+ $(,)? }
    ) => {
        $crate::string_enum! {
            clr = concat!("LeoHR.Server.Models.Entities.LeoHr.", stringify!($name));
            $(#[$meta])* $vis enum $name { $($(#[$vmeta])* $variant),+ }
        }
    };
    (
        clr = $clr:expr;
        $(#[$meta:meta])*
        $vis:vis enum $name:ident { $($(#[$vmeta:meta])* $variant:ident),+ $(,)? }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        $vis enum $name {
            $($(#[$vmeta])* #[allow(missing_docs)] $variant),+
        }

        impl $name {
            /// Every member, in declaration (= C# numeric) order.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];
            /// The C# type name, for error messages.
            pub const CLR_NAME: &'static str = $clr;

            /// The member name, as stored and sent.
            pub const fn as_str(self) -> &'static str {
                match self { $(Self::$variant => stringify!($variant)),+ }
            }

            /// The C# numeric value (declaration index).
            pub fn ordinal(self) -> usize {
                Self::ALL.iter().position(|v| *v == self).unwrap_or_default()
            }

            /// Exact (case-sensitive) member name lookup, as used for database values.
            pub fn from_name(name: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|v| v.as_str() == name)
            }
        }

        impl ::std::default::Default for $name {
            fn default() -> Self {
                Self::ALL[0]
            }
        }

        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl ::std::str::FromStr for $name {
            type Err = $crate::json::ParseEnumError;

            /// Like .NET `Enum.Parse(ignoreCase: true)` plus MVC's "defined values only" check.
            fn from_str(text: &str) -> ::std::result::Result<Self, Self::Err> {
                let text = text.trim();
                if let Some(v) = Self::ALL.iter().copied().find(|v| v.as_str().eq_ignore_ascii_case(text)) {
                    return Ok(v);
                }
                match text.parse::<i64>() {
                    Ok(n) => usize::try_from(n)
                        .ok()
                        .and_then(|i| Self::ALL.get(i).copied())
                        .ok_or($crate::json::ParseEnumError::Undefined),
                    Err(_) => Err($crate::json::ParseEnumError::Invalid),
                }
            }
        }

        impl $crate::extract::QueryValue for $name {
            fn parse_query(text: &str) -> ::std::result::Result<Self, $crate::json::ParseEnumError> {
                text.parse()
            }
            const IS_ENUM: bool = true;
        }

        impl $crate::__private::serde::Serialize for $name {
            fn serialize<S: $crate::__private::serde::Serializer>(&self, s: S) -> ::std::result::Result<S::Ok, S::Error> {
                s.serialize_str(self.as_str())
            }
        }

        impl<'de> $crate::__private::serde::Deserialize<'de> for $name {
            fn deserialize<D: $crate::__private::serde::Deserializer<'de>>(d: D) -> ::std::result::Result<Self, D::Error> {
                struct V;
                impl<'de> $crate::__private::serde::de::Visitor<'de> for V {
                    type Value = $name;
                    fn expecting(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                        f.write_str($name::CLR_NAME)
                    }
                    fn visit_str<E: $crate::__private::serde::de::Error>(self, v: &str) -> ::std::result::Result<$name, E> {
                        v.parse().map_err(|_| E::custom(format_args!("The JSON value could not be converted to {}.", $name::CLR_NAME)))
                    }
                    fn visit_u64<E: $crate::__private::serde::de::Error>(self, v: u64) -> ::std::result::Result<$name, E> {
                        usize::try_from(v)
                            .ok()
                            .and_then(|i| $name::ALL.get(i).copied())
                            .ok_or_else(|| E::custom(format_args!("The JSON value could not be converted to {}.", $name::CLR_NAME)))
                    }
                    fn visit_i64<E: $crate::__private::serde::de::Error>(self, v: i64) -> ::std::result::Result<$name, E> {
                        u64::try_from(v)
                            .map_err(|_| E::custom(format_args!("The JSON value could not be converted to {}.", $name::CLR_NAME)))
                            .and_then(|u| self.visit_u64(u))
                    }
                }
                d.deserialize_any(V)
            }
        }

        impl $crate::__private::sqlx::Type<$crate::__private::sqlx::Postgres> for $name {
            fn type_info() -> $crate::__private::sqlx::postgres::PgTypeInfo {
                <::std::string::String as $crate::__private::sqlx::Type<$crate::__private::sqlx::Postgres>>::type_info()
            }
            fn compatible(ty: &$crate::__private::sqlx::postgres::PgTypeInfo) -> bool {
                <::std::string::String as $crate::__private::sqlx::Type<$crate::__private::sqlx::Postgres>>::compatible(ty)
            }
        }

        impl $crate::__private::sqlx::postgres::PgHasArrayType for $name {
            fn array_type_info() -> $crate::__private::sqlx::postgres::PgTypeInfo {
                <::std::string::String as $crate::__private::sqlx::postgres::PgHasArrayType>::array_type_info()
            }
            fn array_compatible(ty: &$crate::__private::sqlx::postgres::PgTypeInfo) -> bool {
                <::std::string::String as $crate::__private::sqlx::postgres::PgHasArrayType>::array_compatible(ty)
            }
        }

        impl<'r> $crate::__private::sqlx::Decode<'r, $crate::__private::sqlx::Postgres> for $name {
            fn decode(
                value: $crate::__private::sqlx::postgres::PgValueRef<'r>,
            ) -> ::std::result::Result<Self, $crate::__private::sqlx::error::BoxDynError> {
                let text = <&str as $crate::__private::sqlx::Decode<'r, $crate::__private::sqlx::Postgres>>::decode(value)?;
                Self::from_name(text).ok_or_else(|| format!("'{text}' is not a {} member", stringify!($name)).into())
            }
        }

        impl $crate::__private::sqlx::Encode<'_, $crate::__private::sqlx::Postgres> for $name {
            fn encode_by_ref(
                &self,
                buf: &mut $crate::__private::sqlx::postgres::PgArgumentBuffer,
            ) -> ::std::result::Result<$crate::__private::sqlx::encode::IsNull, $crate::__private::sqlx::error::BoxDynError> {
                <&str as $crate::__private::sqlx::Encode<'_, $crate::__private::sqlx::Postgres>>::encode(self.as_str(), buf)
            }
        }
    };
}
