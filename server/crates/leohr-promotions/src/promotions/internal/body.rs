//! `[FromBody]` shapes core's `JsonBody` doesn't cover: an optional body (`SendPromotionRequest? request`) and a
//! body bound to a parameter not named `request` (`int[] activityIds`). Same leniency and error shapes as
//! `leohr_core::json::JsonBody`.

use axum::body::Bytes;
use axum::extract::{FromRequest, Request};
use axum::response::{IntoResponse, Response};
use leohr_core::AppError;
use leohr_core::json::{de, is_json_content_type};
use leohr_core::validation::{Validate, ValidationErrors, validate};
use serde::de::DeserializeOwned;

/// `[FromBody] T? request`: no body or JSON `null` binds `None`, as ASP.NET allows an empty body for a nullable
/// parameter.
#[derive(Debug)]
pub struct OptionalJsonBody<T>(pub Option<T>);

impl<S, T> FromRequest<S> for OptionalJsonBody<T>
where
    S: Send + Sync,
    T: DeserializeOwned + Validate,
{
    type Rejection = Response;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        let json = is_json_content_type(req.headers());
        let bytes = Bytes::from_request(req, state)
            .await
            .map_err(IntoResponse::into_response)?;
        if bytes.is_empty() {
            return Ok(Self(None));
        }
        if !json {
            return Err(AppError::UnsupportedMediaType.into_response());
        }
        let value = parse_json(&bytes).map_err(|e| AppError::Validation(e).into_response())?;
        if value.is_null() {
            return Ok(Self(None));
        }
        let body: T = de::from_value(&value).map_err(|e| {
            let mut errors = ValidationErrors::default();
            errors.add(e.path().to_owned(), e.to_string());
            AppError::Validation(errors).into_response()
        })?;
        validate(&body).map_err(IntoResponse::into_response)?;
        Ok(Self(Some(body)))
    }
}

/// `[FromBody] int[] activityIds`: a required JSON array of ids.
#[derive(Debug)]
pub struct ActivityIdsBody(pub Vec<i32>);

const ACTIVITY_IDS: &str = "activityIds";

impl<S: Send + Sync> FromRequest<S> for ActivityIdsBody {
    type Rejection = Response;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        if !is_json_content_type(req.headers()) {
            return Err(AppError::UnsupportedMediaType.into_response());
        }
        let bytes = Bytes::from_request(req, state)
            .await
            .map_err(IntoResponse::into_response)?;
        let required = |mut errors: ValidationErrors| {
            errors.add(ACTIVITY_IDS, format!("The {ACTIVITY_IDS} field is required."));
            AppError::Validation(errors).into_response()
        };
        if bytes.is_empty() {
            let mut errors = ValidationErrors::default();
            errors.add("", "A non-empty request body is required.");
            return Err(required(errors));
        }
        let value = parse_json(&bytes).map_err(required)?;
        if value.is_null() {
            return Err(required(ValidationErrors::default()));
        }
        let ids: Vec<i32> = de::from_value(&value).map_err(|e| {
            let mut errors = ValidationErrors::default();
            errors.add(ACTIVITY_IDS, format!("The {ACTIVITY_IDS} field is required."));
            errors.add(e.path().to_owned(), e.to_string());
            AppError::Validation(errors).into_response()
        })?;
        Ok(Self(ids))
    }
}

fn parse_json(bytes: &[u8]) -> Result<serde_json::Value, ValidationErrors> {
    serde_json::from_slice(bytes).map_err(|e| {
        let mut errors = ValidationErrors::default();
        errors.add(
            "$",
            format!(
                "{e}. Path: $ | LineNumber: {} | BytePositionInLine: {}.",
                e.line().saturating_sub(1),
                e.column()
            ),
        );
        errors
    })
}
