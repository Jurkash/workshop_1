//! Query-string and route-value binding with ASP.NET MVC semantics and messages.
//!
//! Never use `axum::extract::Query` or `Path<i32>`: their rejections are plain-text 400s. Use:
//!
//! * [`QueryParams`] — case-insensitive keys, first value wins, errors collected into one
//!   `ValidationProblemDetails` like MVC model binding;
//! * [`IntRoute`] / [`int_constraint`] for `{id:int}` segments (a non-number means *no route* → 404);
//! * [`bind_int`] for `{id}` segments bound to an `int` parameter (a non-number → 400
//!   "The value 'abc' is not valid.").
//!
//! ```ignore
//! async fn list(_: RequireManage, mut q: QueryParams) -> AppResult<Json<Vec<Dto>>> {
//!     let category: Option<EmailTemplateCategory> = q.required("category");   // [FromQuery, BindRequired]
//!     let include_inactive = q.or_default("includeInactive", false);         // [FromQuery] bool x = false
//!     let status: Option<PromotionStatus> = q.property("Status");             // PromotionFilterModel.Status
//!     q.finish()?;
//!     ...
//! }
//! ```

use axum::extract::{FromRequestParts, Path};
use axum::http::request::Parts;
use chrono::NaiveDate;

use crate::error::AppError;
use crate::json::ParseEnumError;
use crate::validation::ValidationErrors;

/// A type MVC can bind from one query-string value.
pub trait QueryValue: Sized {
    /// Parses one raw value.
    fn parse_query(text: &str) -> Result<Self, ParseEnumError>;
    /// Enums use their own binder messages (never "… for Property.").
    const IS_ENUM: bool = false;
}

impl QueryValue for String {
    fn parse_query(text: &str) -> Result<Self, ParseEnumError> {
        Ok(text.to_owned())
    }
}

macro_rules! numeric_query_value {
    ($($ty:ty),*) => {$(
        impl QueryValue for $ty {
            fn parse_query(text: &str) -> Result<Self, ParseEnumError> {
                let text = text.trim();
                text.strip_prefix('+').unwrap_or(text).parse().map_err(|_| ParseEnumError::Invalid)
            }
        }
    )*};
}
numeric_query_value!(i32, i64, u32, f64);

impl QueryValue for bool {
    fn parse_query(text: &str) -> Result<Self, ParseEnumError> {
        match text.trim() {
            t if t.eq_ignore_ascii_case("true") => Ok(true),
            t if t.eq_ignore_ascii_case("false") => Ok(false),
            _ => Err(ParseEnumError::Invalid),
        }
    }
}

impl QueryValue for NaiveDate {
    fn parse_query(text: &str) -> Result<Self, ParseEnumError> {
        NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d").map_err(|_| ParseEnumError::Invalid)
    }
}

/// The query string of a request, bound parameter by parameter. Call [`QueryParams::finish`] after the last
/// parameter: it returns the 400 with every binding error, or `Ok`.
#[derive(Debug, Default)]
pub struct QueryParams {
    pairs: Vec<(String, String)>,
    errors: ValidationErrors,
}

impl<S: Send + Sync> FromRequestParts<S> for QueryParams {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        Ok(Self::parse(parts.uri.query().unwrap_or_default()))
    }
}

enum Kind {
    Parameter,
    Property,
}

impl QueryParams {
    /// Parses a raw query string (`a=1&b=2`).
    pub fn parse(query: &str) -> Self {
        let pairs = form_urlencoded::parse(query.as_bytes())
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        Self {
            pairs,
            errors: ValidationErrors::default(),
        }
    }

    fn values<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.pairs
            .iter()
            .filter(move |(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// Whether the query contains `name` at all.
    pub fn contains(&self, name: &str) -> bool {
        self.values(name).next().is_some()
    }

    fn bind<T: QueryValue>(&mut self, name: &str, kind: &Kind) -> Option<T> {
        let raw = self.values(name).next()?.to_owned();
        if raw.is_empty() {
            return None;
        }
        match T::parse_query(&raw) {
            Ok(v) => Some(v),
            Err(ParseEnumError::Undefined) => {
                self.errors.add(name, format!("The value '{raw}' is invalid."));
                None
            }
            Err(ParseEnumError::Invalid) => {
                let message = match kind {
                    Kind::Property if !T::IS_ENUM => format!("The value '{raw}' is not valid for {name}."),
                    _ => format!("The value '{raw}' is not valid."),
                };
                self.errors.add(name, message);
                None
            }
        }
    }

    /// `[FromQuery] T? name` — absent or empty is `None`.
    pub fn optional<T: QueryValue>(&mut self, name: &str) -> Option<T> {
        self.bind(name, &Kind::Parameter)
    }

    /// `[FromQuery] T name = default` — absent is `default`; present but empty is an error, as in MVC.
    pub fn or_default<T: QueryValue>(&mut self, name: &str, default: T) -> T {
        if self.values(name).next().is_some_and(str::is_empty) {
            self.errors.add(name, "The value '' is invalid.");
            return default;
        }
        self.bind(name, &Kind::Parameter).unwrap_or(default)
    }

    /// `[FromQuery, BindRequired] T name` — absent (or unparsable) adds MVC's "was not provided" error.
    pub fn required<T: QueryValue>(&mut self, name: &str) -> Option<T> {
        let value = self.bind(name, &Kind::Parameter);
        if value.is_none() {
            self.errors.add(
                name,
                format!("A value for the '{name}' parameter or property was not provided."),
            );
        }
        value
    }

    /// `[FromQuery] List<T>? name` — every occurrence (`?ids=a&ids=b`); empty values are skipped.
    pub fn list<T: QueryValue>(&mut self, name: &str) -> Vec<T> {
        let raw: Vec<String> = self.values(name).filter(|v| !v.is_empty()).map(str::to_owned).collect();
        raw.iter()
            .filter_map(|v| match T::parse_query(v) {
                Ok(x) => Some(x),
                Err(_) => {
                    self.errors.add(name, format!("The value '{v}' is not valid."));
                    None
                }
            })
            .collect()
    }

    /// A property of a `[FromQuery]` filter model (e.g. `PromotionFilterModel.Status`). Pass the C# property
    /// name (`"Status"`, `"PageNumber"`): it is the error key, and query keys match it case-insensitively.
    pub fn property<T: QueryValue>(&mut self, property: &str) -> Option<T> {
        self.bind(property, &Kind::Property)
    }

    /// A list property of a `[FromQuery]` filter model (`HrManagers`).
    pub fn property_list<T: QueryValue>(&mut self, property: &str) -> Vec<T> {
        self.list(property)
    }

    /// `Ok` when every parameter bound, otherwise the 400 `ValidationProblemDetails`.
    pub fn finish(self) -> Result<(), AppError> {
        self.errors.into_result()
    }

    /// The errors so far (merge them with others when several sources fail at once).
    pub fn into_errors(self) -> ValidationErrors {
        self.errors
    }
}

/// ASP.NET's `{x:int}` route constraint: a value that isn't an `int` means the route does not match (404).
pub fn int_constraint(value: &str) -> Result<i32, AppError> {
    value
        .strip_prefix('+')
        .unwrap_or(value)
        .parse()
        .map_err(|_| AppError::NoEndpoint)
}

/// An `int` action parameter bound from an unconstrained `{name}` segment: 400 "The value 'x' is not valid.".
pub fn bind_int(name: &str, value: &str) -> Result<i32, AppError> {
    value
        .trim()
        .strip_prefix('+')
        .unwrap_or(value.trim())
        .parse()
        .map_err(|_| {
            let mut errors = ValidationErrors::default();
            errors.add(name, format!("The value '{value}' is not valid."));
            AppError::Validation(errors)
        })
}

/// The single `{id:int}` segment of a route, with route-constraint semantics ([`int_constraint`]).
#[derive(Debug, Clone, Copy)]
pub struct IntRoute(pub i32);

impl<S: Send + Sync> FromRequestParts<S> for IntRoute {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let Path(raw) = Path::<String>::from_request_parts(parts, state)
            .await
            .map_err(|_| AppError::NoEndpoint)?;
        int_constraint(&raw).map(Self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binding_errors_match_mvc() {
        let mut q = QueryParams::parse("STATUS=x&pageNumber=y&includeInactive=yes");
        let _: Option<String> = q.property("Status");
        let page: Option<i32> = q.property("PageNumber");
        let flag = q.or_default("includeInactive", false);
        let missing: Option<i32> = q.required("employeeId");
        assert_eq!((page, flag, missing), (None, false, None));
        let errors = q.into_errors();
        assert_eq!(
            errors.get("PageNumber").unwrap(),
            ["The value 'y' is not valid for PageNumber."]
        );
        assert_eq!(
            errors.get("includeInactive").unwrap(),
            ["The value 'yes' is not valid."]
        );
        assert_eq!(
            errors.get("employeeId").unwrap(),
            ["A value for the 'employeeId' parameter or property was not provided."]
        );
    }
}
