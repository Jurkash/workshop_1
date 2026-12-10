//! C# `[OwnerOrManager]` as an extractor, so it answers before the body is read: in ASP.NET it is an
//! authorization filter, which runs before model binding.

use std::collections::HashMap;

use axum::extract::{FromRequestParts, Path};
use axum::http::request::Parts;
use leohr_core::auth::{CurrentUser, RequireDefault};
use leohr_core::{AppError, AppState};

/// The controller's `[Authorize]` plus `[OwnerOrManager(ReadOnly = READ_ONLY)]` on the route's `{employeeId}`:
/// managers pass (read-only actions also let `LeoHRManage` read through), anyone else only for their own id.
#[derive(Debug, Clone)]
pub struct OwnerOrManager<const READ_ONLY: bool> {
    /// The signed-in caller.
    pub user: CurrentUser,
    /// The route's `{employeeId}`.
    pub employee_id: String,
}

impl<const READ_ONLY: bool> FromRequestParts<AppState> for OwnerOrManager<READ_ONLY> {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let user = RequireDefault::from_request_parts(parts, state).await?.user;
        let employee_id = Path::<HashMap<String, String>>::from_request_parts(parts, state)
            .await
            .ok()
            .and_then(|Path(mut values)| values.remove("employeeId"))
            .unwrap_or_default();
        user.owner_or_manager(&employee_id, READ_ONLY)?;
        Ok(Self { user, employee_id })
    }
}
