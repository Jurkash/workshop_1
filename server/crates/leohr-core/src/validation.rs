//! DataAnnotations-compatible request validation, producing ASP.NET's `ValidationProblemDetails`.
//!
//! Implement [`Validate`] on every request DTO and mirror the C# attributes one by one, using the C# property
//! name (PascalCase) as the key — that is what ASP.NET writes (`"Name"`, `"Templates[0].TemplateId"`).
//! Remember the *implicit* `[Required]`: with nullable reference types on, every non-nullable C# `string`,
//! list or object property is required even without the attribute.
//!
//! ```
//! use leohr_core::validation::{Validate, Validator};
//! struct SaveTypeRequest { name: Option<String>, description: Option<String>, templates: Option<Vec<i32>> }
//! impl Validate for SaveTypeRequest {
//!     fn validate(&self, v: &mut Validator) {
//!         v.required_str("Name", self.name.as_deref());
//!         v.max_length("Name", self.name.as_deref(), 100);
//!         v.max_length("Description", self.description.as_deref(), 200);
//!         v.required("Templates", &self.templates);
//!     }
//! }
//! ```

use crate::error::AppError;

/// Validation errors keyed by property path, in the order they were found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValidationErrors {
    entries: Vec<(String, Vec<String>)>,
}

impl ValidationErrors {
    /// Adds `message` under `key` (keys keep their first-seen order).
    pub fn add(&mut self, key: impl Into<String>, message: impl Into<String>) {
        let key = key.into();
        match self.entries.iter_mut().find(|(k, _)| *k == key) {
            Some((_, messages)) => messages.push(message.into()),
            None => self.entries.push((key, vec![message.into()])),
        }
    }

    /// True when nothing was added.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Moves every error of `other` into `self`.
    pub fn extend(&mut self, other: Self) {
        for (key, messages) in other.entries {
            messages.into_iter().for_each(|m| self.add(key.clone(), m));
        }
    }

    /// The `errors` object of `ValidationProblemDetails`.
    pub fn to_json(&self) -> serde_json::Value {
        let map = self
            .entries
            .iter()
            .map(|(k, v)| (k.clone(), serde_json::json!(v)))
            .collect();
        serde_json::Value::Object(map)
    }

    /// `Ok` when empty, otherwise the 400 error.
    pub fn into_result(self) -> Result<(), AppError> {
        if self.is_empty() {
            Ok(())
        } else {
            Err(AppError::Validation(self))
        }
    }

    /// Messages recorded for `key` (for tests).
    pub fn get(&self, key: &str) -> Option<&[String]> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_slice())
    }
}

/// A request DTO with DataAnnotations rules. [`crate::json::JsonBody`] calls it after deserializing.
pub trait Validate {
    /// Records every rule violation on `v`.
    fn validate(&self, v: &mut Validator);
}

/// Accumulates rule violations under the C# property names. Every rule except the `required*` ones
/// treats `None` as valid, like DataAnnotations treats `null`.
#[derive(Debug, Default)]
pub struct Validator {
    errors: ValidationErrors,
    prefix: String,
}

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

impl Validator {
    /// An empty validator.
    pub fn new() -> Self {
        Self::default()
    }

    fn key(&self, field: &str) -> String {
        if self.prefix.is_empty() {
            field.to_owned()
        } else {
            format!("{}.{field}", self.prefix)
        }
    }

    /// Records a custom message under `field`.
    pub fn add(&mut self, field: &str, message: impl Into<String>) {
        let key = self.key(field);
        self.errors.add(key, message);
    }

    /// `[Required]` on a string: fails for null, empty and whitespace-only. Returns whether it passed.
    pub fn required_str(&mut self, field: &str, value: Option<&str>) -> bool {
        let ok = value.is_some_and(|s| !s.trim().is_empty());
        if !ok {
            self.add(field, format!("The {field} field is required."));
        }
        ok
    }

    /// `[Required]` (explicit or implicit) on a list or object: fails only for null. Returns whether it passed.
    pub fn required<T>(&mut self, field: &str, value: &Option<T>) -> bool {
        if value.is_none() {
            self.add(field, format!("The {field} field is required."));
        }
        value.is_some()
    }

    /// `[MaxLength(n)]` on a string (length in UTF-16 units, like .NET).
    pub fn max_length(&mut self, field: &str, value: Option<&str>, max: usize) {
        if value.is_some_and(|s| utf16_len(s) > max) {
            self.add(
                field,
                format!("The field {field} must be a string or array type with a maximum length of '{max}'."),
            );
        }
    }

    /// `[MaxLength(n)]` on a list.
    pub fn max_items<T>(&mut self, field: &str, value: Option<&[T]>, max: usize) {
        if value.is_some_and(|items| items.len() > max) {
            self.add(
                field,
                format!("The field {field} must be a string or array type with a maximum length of '{max}'."),
            );
        }
    }

    /// `[MinLength(n)]` on a string.
    pub fn min_length(&mut self, field: &str, value: Option<&str>, min: usize) {
        if value.is_some_and(|s| utf16_len(s) < min) {
            self.add(
                field,
                format!("The field {field} must be a string or array type with a minimum length of '{min}'."),
            );
        }
    }

    /// `[MinLength(n)]` on a list.
    pub fn min_items<T>(&mut self, field: &str, value: Option<&[T]>, min: usize) {
        if value.is_some_and(|items| items.len() < min) {
            self.add(
                field,
                format!("The field {field} must be a string or array type with a minimum length of '{min}'."),
            );
        }
    }

    /// `[StringLength(max)]` / `[StringLength(max, MinimumLength = min)]`.
    pub fn string_length(&mut self, field: &str, value: Option<&str>, min: usize, max: usize) {
        let Some(len) = value.map(utf16_len) else { return };
        if len > max || len < min {
            let message = if min == 0 {
                format!("The field {field} must be a string with a maximum length of {max}.")
            } else {
                format!(
                    "The field {field} must be a string with a minimum length of {min} and a maximum length of {max}."
                )
            };
            self.add(field, message);
        }
    }

    /// `[Range(min, max)]` (inclusive).
    pub fn range<N: PartialOrd + std::fmt::Display>(&mut self, field: &str, value: Option<N>, min: N, max: N) {
        if value.is_some_and(|v| v < min || v > max) {
            self.add(field, format!("The field {field} must be between {min} and {max}."));
        }
    }

    /// `[AllowedValues(...)]`.
    pub fn allowed_values<T: PartialEq>(&mut self, field: &str, value: Option<&T>, allowed: &[T]) {
        if value.is_some_and(|v| !allowed.contains(v)) {
            self.add(
                field,
                format!("The {field} field does not equal any of the values specified in AllowedValuesAttribute."),
            );
        }
    }

    /// `[Url]`: only checks for an `http://`, `https://` or `ftp://` prefix, exactly like .NET.
    pub fn url(&mut self, field: &str, value: Option<&str>) {
        let valid = |s: &str| {
            let lower = s.to_ascii_lowercase();
            ["http://", "https://", "ftp://"].iter().any(|p| lower.starts_with(p))
        };
        if value.is_some_and(|s| !valid(s)) {
            self.add(
                field,
                format!("The {field} field is not a valid fully-qualified http, https, or ftp URL."),
            );
        }
    }

    /// Validates a nested object under `field` (keys become `Field.Inner`).
    pub fn nested<T: Validate>(&mut self, field: &str, value: Option<&T>) {
        if let Some(value) = value {
            let key = self.key(field);
            let saved = std::mem::replace(&mut self.prefix, key);
            value.validate(self);
            self.prefix = saved;
        }
    }

    /// Validates each item of a list under `field` (keys become `Field[0].Inner`).
    pub fn each<T: Validate>(&mut self, field: &str, items: Option<&[T]>) {
        for (i, item) in items.unwrap_or_default().iter().enumerate() {
            let key = self.key(&format!("{field}[{i}]"));
            let saved = std::mem::replace(&mut self.prefix, key);
            item.validate(self);
            self.prefix = saved;
        }
    }

    /// The collected errors.
    pub fn into_errors(self) -> ValidationErrors {
        self.errors
    }

    /// `Ok` when every rule passed, otherwise the 400 `ValidationProblemDetails` error.
    pub fn finish(self) -> Result<(), AppError> {
        self.errors.into_result()
    }
}

/// Runs [`Validate`] on `value` and returns the 400 error when any rule fails.
pub fn validate<T: Validate>(value: &T) -> Result<(), AppError> {
    let mut v = Validator::new();
    value.validate(&mut v);
    v.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Item {
        id: Option<String>,
    }
    impl Validate for Item {
        fn validate(&self, v: &mut Validator) {
            v.required_str("Id", self.id.as_deref());
        }
    }

    #[test]
    fn messages_match_data_annotations() {
        let mut v = Validator::new();
        v.required_str("Name", Some("   "));
        v.max_length("EmployeeId", Some(&"x".repeat(101)), 100);
        v.range("Points", Some(5000), 0, 1000);
        v.each("Items", Some(&[Item { id: None }][..]));
        let errors = v.into_errors();
        assert_eq!(errors.get("Name").unwrap(), ["The Name field is required."]);
        assert_eq!(
            errors.get("EmployeeId").unwrap(),
            ["The field EmployeeId must be a string or array type with a maximum length of '100'."]
        );
        assert_eq!(
            errors.get("Points").unwrap(),
            ["The field Points must be between 0 and 1000."]
        );
        assert_eq!(errors.get("Items[0].Id").unwrap(), ["The Id field is required."]);
    }
}
