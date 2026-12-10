//! The error type every service and handler returns, and its HTTP mapping.
//!
//! Two families, as in the C# server:
//!
//! * **Result failures** (C# `Result.Fail(new XxxError(...))` + `.ToActionResult()`): body
//!   `{"errors":[{"errorMessage","propertyName","errorCode"}]}`, status from the *first* error —
//!   `NotFound` 404, `Forbidden` 403, `Duplicate` 409, `ServiceUnavailable` 503, anything else 400.
//! * **Framework responses** ASP.NET produces itself: 401/403 with an empty body, `ValidationProblemDetails`
//!   (400), `ProblemDetails` 404 (`NotFound()`, `[FeatureGate]`), 415, and an empty 500.

use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Serialize;

use crate::json::{Json, camel_case};
use crate::validation::ValidationErrors;

/// Shorthand for service and handler results.
pub type AppResult<T> = Result<T, AppError>;

/// A successful result without a value: 204, empty body (C# `Result.Ok()` + `.ToActionResult()`).
/// Handlers of such use cases return `AppResult<NoContent>`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoContent;

impl IntoResponse for NoContent {
    fn into_response(self) -> Response {
        StatusCode::NO_CONTENT.into_response()
    }
}

/// The kind of one result failure; decides the status code when it is the first error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    /// C# `NotFoundError` → 404.
    NotFound,
    /// C# `ForbiddenError` → 403 (with an error body, unlike [`AppError::Forbid`]).
    Forbidden,
    /// C# `DuplicateResourceError` → 409, `errorCode` `DUPLICATE_RESOURCE`.
    Duplicate,
    /// C# `ServiceUnavailableError` → 503.
    ServiceUnavailable,
    /// C# `BusinessRuleError` → 400.
    BusinessRule,
    /// A plain FluentResults `Error` → 400.
    Generic,
}

/// One entry of the C# `ErrorResponse.errors` list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// Decides the status code when this is the first failure.
    pub kind: FailureKind,
    /// `errorMessage`.
    pub message: String,
    /// `propertyName`, as given in C# (PascalCase); camel-cased when written.
    pub property_name: Option<String>,
    /// `errorCode`.
    pub error_code: Option<&'static str>,
}

/// The error of every LeoHR operation. Converts into the exact HTTP response the C# server gives.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// One or more result failures (C# `Result.Fail`).
    #[error("{}", .0.first().map_or("request failed", |f| f.message.as_str()))]
    Failures(Vec<Failure>),
    /// DataAnnotations / model-binding errors → 400 `ValidationProblemDetails`.
    #[error("validation failed")]
    Validation(ValidationErrors),
    /// Not signed in → 401, empty body (the auth middleware adds `WWW-Authenticate`).
    #[error("unauthorized")]
    Unauthorized,
    /// Signed in but not allowed (policy or `ForbidResult`) → 403, empty body.
    #[error("forbidden")]
    Forbid,
    /// `return NotFound();` or a disabled `[FeatureGate]` → 404 `ProblemDetails`.
    #[error("not found")]
    NotFoundProblem,
    /// No endpoint (unknown route, failed route constraint) → 404, empty body.
    #[error("no endpoint")]
    NoEndpoint,
    /// Body without a JSON content type → 415 `ProblemDetails`.
    #[error("unsupported media type")]
    UnsupportedMediaType,
    /// An unexpected failure (C# unhandled exception) → 500, empty body; the cause is logged, never sent.
    #[error("internal error: {0}")]
    Internal(String),
}

impl AppError {
    fn failure(
        kind: FailureKind,
        message: String,
        property_name: Option<&str>,
        error_code: Option<&'static str>,
    ) -> Self {
        Self::Failures(vec![Failure {
            kind,
            message,
            property_name: property_name.filter(|p| !p.is_empty()).map(str::to_owned),
            error_code,
        }])
    }

    /// C# `new NotFoundError(resourceType, resourceId)`: "`{type}` with id `{id}` not found."
    pub fn not_found(resource_type: &str, resource_id: impl std::fmt::Display) -> Self {
        Self::failure(
            FailureKind::NotFound,
            format!("{resource_type} with id {resource_id} not found."),
            None,
            None,
        )
    }

    /// C# `new NotFoundError(resourceType, resourceId, propertyName)`.
    pub fn not_found_for(resource_type: &str, resource_id: impl std::fmt::Display, property_name: &str) -> Self {
        let message = format!("{resource_type} with id {resource_id} not found.");
        Self::failure(FailureKind::NotFound, message, Some(property_name), None)
    }

    /// C# `new BusinessRuleError(message)` → 400.
    pub fn business_rule(message: impl Into<String>) -> Self {
        Self::failure(FailureKind::BusinessRule, message.into(), None, None)
    }

    /// C# `new BusinessRuleError(message, propertyName)` → 400 with `propertyName`.
    pub fn business_rule_for(message: impl Into<String>, property_name: &str) -> Self {
        Self::failure(FailureKind::BusinessRule, message.into(), Some(property_name), None)
    }

    /// C# `new ForbiddenError(message)` → 403 with an error body.
    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::failure(FailureKind::Forbidden, message.into(), None, None)
    }

    /// C# `new ServiceUnavailableError(message)` → 503.
    pub fn service_unavailable(message: impl Into<String>) -> Self {
        Self::failure(FailureKind::ServiceUnavailable, message.into(), None, None)
    }

    /// C# `new DuplicateResourceError(message)` → 409, `errorCode` `DUPLICATE_RESOURCE`.
    pub fn duplicate(message: impl Into<String>) -> Self {
        Self::failure(FailureKind::Duplicate, message.into(), None, Some(DUPLICATE_RESOURCE))
    }

    /// C# `new DuplicateResourceError(resourceType, resourceId, propertyName?)`.
    pub fn duplicate_resource(
        resource_type: &str,
        resource_id: impl std::fmt::Display,
        property_name: Option<&str>,
    ) -> Self {
        let message = match property_name.filter(|p| !p.is_empty()) {
            None => format!("{resource_type} '{resource_id}' already exists."),
            Some(p) => format!("{resource_type} with {p} '{resource_id}' already exists."),
        };
        Self::failure(FailureKind::Duplicate, message, property_name, Some(DUPLICATE_RESOURCE))
    }

    /// A plain C# `new Error(message)` → 400.
    pub fn generic(message: impl Into<String>) -> Self {
        Self::failure(FailureKind::Generic, message.into(), None, None)
    }

    /// An unexpected failure; logged at error level when converted into a response.
    pub fn internal(cause: impl std::fmt::Display) -> Self {
        Self::Internal(cause.to_string())
    }

    /// The status code this error maps to.
    pub fn status(&self) -> StatusCode {
        match self {
            Self::Failures(failures) => match failures.first().map(|f| f.kind) {
                Some(FailureKind::NotFound) => StatusCode::NOT_FOUND,
                Some(FailureKind::Forbidden) => StatusCode::FORBIDDEN,
                Some(FailureKind::Duplicate) => StatusCode::CONFLICT,
                Some(FailureKind::ServiceUnavailable) => StatusCode::SERVICE_UNAVAILABLE,
                _ => StatusCode::BAD_REQUEST,
            },
            Self::Validation(_) => StatusCode::BAD_REQUEST,
            Self::Unauthorized => StatusCode::UNAUTHORIZED,
            Self::Forbid => StatusCode::FORBIDDEN,
            Self::NotFoundProblem | Self::NoEndpoint => StatusCode::NOT_FOUND,
            Self::UnsupportedMediaType => StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Self::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    /// Whether this is a result failure of the given kind (handy for `if let` around port calls).
    pub fn is_kind(&self, kind: FailureKind) -> bool {
        matches!(self, Self::Failures(f) if f.first().is_some_and(|x| x.kind == kind))
    }
}

/// `errorCode` of every duplicate-resource failure.
pub const DUPLICATE_RESOURCE: &str = "DUPLICATE_RESOURCE";

impl From<sqlx::Error> for AppError {
    fn from(e: sqlx::Error) -> Self {
        Self::Internal(format!("database: {e}"))
    }
}

/// C# `ErrorResponse`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ErrorResponse<'a> {
    errors: Vec<ErrorDetail<'a>>,
}

/// C# `ErrorDetail`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ErrorDetail<'a> {
    error_message: &'a str,
    property_name: Option<String>,
    error_code: Option<&'a str>,
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let status = self.status();
        match self {
            Self::Failures(failures) => {
                let mut errors: Vec<ErrorDetail<'_>> = failures
                    .iter()
                    .map(|f| ErrorDetail {
                        error_message: &f.message,
                        property_name: f.property_name.as_deref().map(camel_case),
                        error_code: f.error_code,
                    })
                    .collect();
                if errors.is_empty() {
                    errors.push(ErrorDetail {
                        error_message: "An error occurred.",
                        property_name: None,
                        error_code: None,
                    });
                }
                (status, Json(ErrorResponse { errors })).into_response()
            }
            Self::Validation(errors) => problem::validation(&errors),
            Self::NotFoundProblem => problem::status_only(StatusCode::NOT_FOUND, "15.5.5", "Not Found"),
            Self::UnsupportedMediaType => {
                problem::status_only(StatusCode::UNSUPPORTED_MEDIA_TYPE, "15.5.16", "Unsupported Media Type")
            }
            Self::Internal(cause) => {
                tracing::error!(%cause, "request failed with an unexpected error");
                status.into_response()
            }
            Self::Unauthorized | Self::Forbid | Self::NoEndpoint => status.into_response(),
        }
    }
}

/// RFC 9457 problem responses in the exact shape ASP.NET writes them.
pub mod problem {
    use super::*;

    /// A W3C `traceparent`-style id like ASP.NET's `traceId` (`00-<32 hex>-<16 hex>-02`, the "random trace id" flag .NET sets).
    pub fn trace_id() -> String {
        let trace: u128 = rand::random();
        let span: u64 = rand::random();
        format!("00-{trace:032x}-{span:016x}-02")
    }

    fn problem_json(status: StatusCode, body: serde_json::Value) -> Response {
        let mut response = (status, Json(body)).into_response();
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/problem+json; charset=utf-8"),
        );
        response
    }

    /// `ProblemDetails` with only type/title/status/traceId (e.g. `NotFound()`, 415).
    pub fn status_only(status: StatusCode, rfc_section: &str, title: &str) -> Response {
        problem_json(
            status,
            serde_json::json!({
                "type": format!("https://tools.ietf.org/html/rfc9110#section-{rfc_section}"),
                "title": title,
                "status": status.as_u16(),
                "traceId": trace_id(),
            }),
        )
    }

    /// `ValidationProblemDetails` (400).
    pub fn validation(errors: &ValidationErrors) -> Response {
        problem_json(
            StatusCode::BAD_REQUEST,
            serde_json::json!({
                "type": "https://tools.ietf.org/html/rfc9110#section-15.5.1",
                "title": "One or more validation errors occurred.",
                "status": 400,
                "errors": errors.to_json(),
                "traceId": trace_id(),
            }),
        )
    }

    /// `Results.Problem(detail)` → 500 `ProblemDetails` (used by `/api/health/db`).
    pub fn server_error(detail: &str) -> Response {
        problem_json(
            StatusCode::INTERNAL_SERVER_ERROR,
            serde_json::json!({
                "type": "https://tools.ietf.org/html/rfc9110#section-15.6.1",
                "title": "An error occurred while processing your request.",
                "status": 500,
                "detail": detail,
                "traceId": trace_id(),
            }),
        )
    }
}
