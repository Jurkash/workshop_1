//! Thin handlers of `ActivitiesController`: extract → one service call → response.

use axum::extract::{Path, State};
use axum::response::Response;
use leohr_core::auth::{Authorized, RequireDefault, policy};
use leohr_core::entities::EditMode;
use leohr_core::extract::{QueryParams, bind_int};
use leohr_core::json::{self, BaseUrl, Json, JsonBody};
use leohr_core::{AppResult, AppState, NoContent};

use super::dto::{ActivityDto, CategorizedActivity, CreateActivityRequest, UpdateActivityRequest};
use super::service;

/// `GET api/activities?category=&includeInactive=`.
pub async fn get_all(
    _: RequireDefault,
    State(state): State<AppState>,
    mut q: QueryParams,
) -> AppResult<Json<Vec<ActivityDto>>> {
    let category: Option<String> = q.optional("category");
    let include_inactive = q.or_default("includeInactive", false);
    q.finish()?;
    service::get_all(&state, category.as_deref(), include_inactive)
        .await
        .map(Json)
}

/// `GET api/activities/group`.
pub async fn get_all_grouped(
    _: RequireDefault,
    State(state): State<AppState>,
) -> AppResult<Json<Vec<CategorizedActivity>>> {
    service::get_grouped(&state).await.map(Json)
}

/// `GET api/activities/{id}`.
pub async fn get_by_id(
    _: RequireDefault,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<ActivityDto>> {
    let id = bind_int("id", &id)?;
    service::get_by_id(&state, id).await.map(Json)
}

/// `POST api/activities` — `ManageAdmin`; 201 with the activity.
pub async fn create(
    _: Authorized<(policy::Default, policy::ManageAdmin)>,
    State(state): State<AppState>,
    base: BaseUrl,
    JsonBody(request): JsonBody<CreateActivityRequest>,
) -> AppResult<Response> {
    let dto = service::create(&state, request).await?;
    let location = format!("/api/activities/{}", dto.id);
    Ok(json::created(&base, &location, dto))
}

/// `PUT api/activities/{id}?mode=Soft|Hard` — `ManageAdmin`.
pub async fn update(
    user: Authorized<(policy::Default, policy::ManageAdmin)>,
    State(state): State<AppState>,
    Path(id): Path<String>,
    mut q: QueryParams,
    JsonBody(request): JsonBody<UpdateActivityRequest>,
) -> AppResult<Json<ActivityDto>> {
    let id = bind_int("id", &id)?;
    let mode = q.or_default("mode", EditMode::Soft);
    q.finish()?;
    service::update(&state, &user, id, request, mode).await.map(Json)
}

/// `PATCH api/activities/{id}/reactivate` — `ManageAdmin`.
pub async fn reactivate(
    _: Authorized<(policy::Default, policy::ManageAdmin)>,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<ActivityDto>> {
    let id = bind_int("id", &id)?;
    service::reactivate(&state, id).await.map(Json)
}

/// `DELETE api/activities/{id}` — `ManageAdmin`; deactivates, 204.
pub async fn delete(
    _: Authorized<(policy::Default, policy::ManageAdmin)>,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<NoContent> {
    let id = bind_int("id", &id)?;
    service::delete(&state, id).await?;
    Ok(NoContent)
}
