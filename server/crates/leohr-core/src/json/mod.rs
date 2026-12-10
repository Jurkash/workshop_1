//! JSON conventions of the C# server (System.Text.Json web defaults + `JsonStringEnumConverter`).
//!
//! * Responses: use [`Json`] (never `axum::Json`). camelCase names (`#[serde(rename_all = "camelCase")]`), nulls
//!   written, non-ASCII written as-is except what ASP.NET's relaxed encoder escapes ([`formatter`]).
//! * Requests: use [`JsonBody`]. It accepts what ASP.NET accepts — case-insensitive property names, numbers sent as
//!   strings, enum names in any case or as numbers, unknown properties ignored — and rejects the rest with the
//!   same status and `ValidationProblemDetails` shape ([`de`]).
//! * `DateTime` moments: `#[serde(with = "leohr_core::json::datetime")]` (or `datetime::option`); `DateOnly`
//!   is a plain `chrono::NaiveDate` (`"2026-11-19"`). Enums: [`crate::string_enum!`].
//! * Text columns holding JSON (C# `HasConversion` with `JsonSerializer`): [`JsonText`].

pub mod datetime;
pub mod de;
mod enums;
pub mod formatter;
mod json_text;

use axum::extract::{FromRequest, FromRequestParts, Request};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use serde::de::DeserializeOwned;

pub use enums::ParseEnumError;
pub use json_text::JsonText;

use crate::error::AppError;
use crate::validation::{Validate, ValidationErrors};

/// The C# action parameter name every `[FromBody]` uses; ASP.NET reports a missing body under it.
const BODY_PARAMETER: &str = "request";

/// A JSON response written like ASP.NET MVC writes it (`application/json; charset=utf-8`).
#[derive(Debug, Clone, Copy, Default)]
pub struct Json<T>(pub T);

impl<T: Serialize> IntoResponse for Json<T> {
    fn into_response(self) -> Response {
        match formatter::to_vec_relaxed(&self.0) {
            Ok(bytes) => {
                let mut response = bytes.into_response();
                response.headers_mut().insert(
                    header::CONTENT_TYPE,
                    HeaderValue::from_static("application/json; charset=utf-8"),
                );
                response
            }
            Err(e) => AppError::internal(format!("serializing response: {e}")).into_response(),
        }
    }
}

/// C# `Ok(value)` where the value may be null: ASP.NET answers a null object with 204 and no body.
pub fn ok_or_no_content<T: Serialize>(value: Option<T>) -> Response {
    match value {
        Some(value) => Json(value).into_response(),
        None => StatusCode::NO_CONTENT.into_response(),
    }
}

/// 201 Created with an absolute `Location`, like C# `CreatedAtAction(...)`.
pub fn created<T: Serialize>(base: &BaseUrl, path: &str, body: T) -> Response {
    let mut response = (StatusCode::CREATED, Json(body)).into_response();
    if let Ok(location) = HeaderValue::from_str(&format!("{}{path}", base.0)) {
        response.headers_mut().insert(header::LOCATION, location);
    }
    response
}

/// `http://{Host}` of the current request — what ASP.NET uses to build `Location` headers behind Nginx.
#[derive(Debug, Clone)]
pub struct BaseUrl(pub String);

impl<S: Send + Sync> FromRequestParts<S> for BaseUrl {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let host = parts
            .headers
            .get(header::HOST)
            .and_then(|h| h.to_str().ok())
            .or_else(|| parts.uri.authority().map(|a| a.as_str()))
            .unwrap_or("localhost");
        Ok(Self(format!("http://{host}")))
    }
}

/// A `[FromBody]` request DTO: deserialized like System.Text.Json web defaults, then validated with
/// [`Validate`]. Put it *after* the policy extractor in the handler signature (ASP.NET authorizes first).
#[derive(Debug, Clone)]
pub struct JsonBody<T>(pub T);

impl<S, T> FromRequest<S> for JsonBody<T>
where
    S: Send + Sync,
    T: DeserializeOwned + Validate,
{
    type Rejection = Response;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        if !is_json_content_type(req.headers()) {
            return Err(AppError::UnsupportedMediaType.into_response());
        }
        let bytes = axum::body::Bytes::from_request(req, state)
            .await
            .map_err(IntoResponse::into_response)?;
        let value = parse_body(&bytes).map_err(|e| AppError::Validation(e).into_response())?;
        let body: T = de::from_value(&value).map_err(|e| {
            let mut errors = ValidationErrors::default();
            errors.add(BODY_PARAMETER, format!("The {BODY_PARAMETER} field is required."));
            errors.add(e.path().to_owned(), e.to_string());
            AppError::Validation(errors).into_response()
        })?;
        crate::validation::validate(&body).map_err(IntoResponse::into_response)?;
        Ok(Self(body))
    }
}

/// `application/json`, `text/json` or `application/*+json` — the media types the C# JSON input formatter accepts.
pub fn is_json_content_type(headers: &HeaderMap) -> bool {
    let Some(value) = headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    let media = value.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
    media == "application/json"
        || media == "text/json"
        || (media.starts_with("application/") && media.ends_with("+json"))
}

fn parse_body(bytes: &[u8]) -> Result<serde_json::Value, ValidationErrors> {
    let mut errors = ValidationErrors::default();
    if bytes.is_empty() {
        errors.add("", "A non-empty request body is required.");
    } else {
        match serde_json::from_slice::<serde_json::Value>(bytes) {
            Ok(serde_json::Value::Null) => {}
            Ok(value) => return Ok(value),
            Err(e) => errors.add(
                "$",
                format!(
                    "{e}. Path: $ | LineNumber: {} | BytePositionInLine: {}.",
                    e.line().saturating_sub(1),
                    e.column()
                ),
            ),
        }
    }
    errors.add(BODY_PARAMETER, format!("The {BODY_PARAMETER} field is required."));
    Err(errors)
}

/// System.Text.Json's `JsonNamingPolicy.CamelCase` (used for `propertyName` in error responses).
pub fn camel_case(name: &str) -> String {
    let mut chars: Vec<char> = name.chars().collect();
    if chars.first().is_none_or(|c| !c.is_uppercase()) {
        return name.to_owned();
    }
    for i in 0..chars.len() {
        if i == 1 && !chars[i].is_uppercase() {
            break;
        }
        let has_next = i + 1 < chars.len();
        if i > 0 && has_next && !chars[i + 1].is_uppercase() {
            if chars[i + 1] == ' ' {
                chars[i] = chars[i].to_lowercase().next().unwrap_or(chars[i]);
            }
            break;
        }
        chars[i] = chars[i].to_lowercase().next().unwrap_or(chars[i]);
    }
    chars.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::camel_case;

    #[test]
    fn camel_case_matches_system_text_json() {
        assert_eq!(camel_case("EmployeeId"), "employeeId");
        assert_eq!(camel_case("URLValue"), "urlValue");
        assert_eq!(camel_case("ID"), "id");
        assert_eq!(camel_case("name"), "name");
        assert_eq!(camel_case("Items[0].Name"), "items[0].Name");
    }
}
