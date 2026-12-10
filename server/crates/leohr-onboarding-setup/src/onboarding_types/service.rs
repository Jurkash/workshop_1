//! Use cases of the `OnboardingTypes` slice (C# `OnboardingTypesService`), one function per C# method.

use std::collections::HashMap;

use leohr_core::audit::AuditStamp;
use leohr_core::auth::CurrentUser;
use leohr_core::{AppError, AppResult};
use sqlx::{Connection, PgPool};

use super::dto::{
    OnboardingTypeDetailDto, OnboardingTypeDto, OnboardingTypesDto, SaveTypeRequest, TypeLibraryTemplateDto,
    TypeTemplateSelectionDto,
};
use super::internal::copy_name::next_copy_name;
use super::internal::library;
use super::internal::queries::{self, RESOURCE_NAME};
use crate::text::clean;

const ACTIVE_NEEDS_TEMPLATE_MESSAGE: &str = "A type needs at least one enabled template to be active.";
const ARCHIVED_NOT_DUPLICABLE_MESSAGE: &str = "An archived type can't be duplicated.";

/// `GET /api/onboarding/types`: every type with its counts, plus the size of the active library.
pub async fn get_all(db: &PgPool) -> AppResult<OnboardingTypesDto> {
    let mut conn = db.acquire().await?;
    let library_template_count =
        sqlx::query_scalar!(r#"SELECT count(*)::int AS "count!" FROM onboarding_task_templates WHERE is_active"#)
            .fetch_one(&mut *conn)
            .await?;
    let types = queries::summaries(&mut conn, None).await?;
    Ok(OnboardingTypesDto {
        library_template_count,
        types,
    })
}

/// `GET /api/onboarding/types/library`.
pub async fn get_library(db: &PgPool) -> AppResult<Vec<TypeLibraryTemplateDto>> {
    let mut conn = db.acquire().await?;
    library::library(&mut conn).await
}

/// `GET /api/onboarding/types/{id}`.
pub async fn get_by_id(db: &PgPool, id: i32) -> AppResult<OnboardingTypeDetailDto> {
    let mut conn = db.acquire().await?;
    let row = sqlx::query!(
        "SELECT id, name, description, is_archived FROM onboarding_types WHERE id = $1",
        id
    )
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| AppError::not_found(RESOURCE_NAME, id))?;
    Ok(OnboardingTypeDetailDto {
        id: row.id,
        name: row.name,
        description: row.description,
        is_archived: row.is_archived,
        templates: queries::selections(&mut conn, id).await?,
    })
}

/// `POST /api/onboarding/types`.
pub async fn create(db: &PgPool, user: &CurrentUser, request: SaveTypeRequest) -> AppResult<OnboardingTypeDto> {
    let mut tx = db.begin().await?;
    queries::validate(&mut tx, &request, None).await?;
    let id = queries::insert_type(
        &mut tx,
        &AuditStamp::for_user(user),
        &request.trimmed_name(),
        clean(request.description.as_deref()).as_deref(),
        request.is_archived,
        request.selections(),
    )
    .await?;
    tx.commit().await?;
    queries::summary(&mut *db.acquire().await?, id).await
}

/// `PUT /api/onboarding/types/{id}`: a change to the archive flag alone keeps "last edited".
pub async fn update(
    db: &PgPool,
    user: &CurrentUser,
    id: i32,
    request: SaveTypeRequest,
) -> AppResult<OnboardingTypeDto> {
    let mut conn = db.acquire().await?;
    let current = sqlx::query!("SELECT name, description FROM onboarding_types WHERE id = $1", id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| AppError::not_found(RESOURCE_NAME, id))?;
    let saved = queries::selections(&mut conn, id).await?;
    queries::validate(&mut conn, &request, Some(id)).await?;

    let name = request.trimmed_name();
    let description = clean(request.description.as_deref());
    let wanted: HashMap<i32, bool> = request
        .selections()
        .iter()
        .map(|t| (t.template_id, t.is_enabled))
        .collect();
    let content_changed = current.name != name
        || current.description != description
        || saved.len() != wanted.len()
        || saved.iter().any(|t| wanted.get(&t.template_id) != Some(&t.is_enabled));

    if !content_changed {
        // A direct update skips the audit stamp: archive and restore must not move "last edited".
        sqlx::query!(
            "UPDATE onboarding_types SET is_archived = $2 WHERE id = $1",
            id,
            request.is_archived
        )
        .execute(&mut *conn)
        .await?;
        return queries::summary(&mut conn, id).await;
    }

    let stamp = AuditStamp::for_user(user);
    let mut tx = Connection::begin(&mut *conn).await?;
    sqlx::query!(
        "UPDATE onboarding_types SET name = $2, description = $3, is_archived = $4, updated_at = $5, updated_by = $6
          WHERE id = $1",
        id,
        name,
        description,
        request.is_archived,
        stamp.at,
        stamp.user_id.as_deref(),
    )
    .execute(&mut *tx)
    .await
    .map_err(|e| queries::name_conflict(e, &name))?;
    let kept: Vec<i32> = wanted.keys().copied().collect();
    sqlx::query!(
        "DELETE FROM onboarding_type_templates WHERE type_id = $1 AND NOT (template_id = ANY($2))",
        id,
        &kept[..]
    )
    .execute(&mut *tx)
    .await?;
    queries::upsert_selections(&mut tx, id, request.selections()).await?;
    tx.commit().await?;
    queries::summary(&mut conn, id).await
}

/// `POST /api/onboarding/types/{id}/duplicate`: an active copy named `… (copy)`, `… (copy 2)`, ….
pub async fn duplicate(db: &PgPool, user: &CurrentUser, id: i32) -> AppResult<OnboardingTypeDto> {
    let mut tx = db.begin().await?;
    let source = sqlx::query!(
        "SELECT name, description, is_archived FROM onboarding_types WHERE id = $1",
        id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::not_found(RESOURCE_NAME, id))?;
    if source.is_archived {
        return Err(AppError::business_rule(ARCHIVED_NOT_DUPLICABLE_MESSAGE));
    }
    let selections: Vec<TypeTemplateSelectionDto> = queries::selections(&mut tx, id).await?;
    let taken = sqlx::query_scalar!("SELECT name FROM onboarding_types")
        .fetch_all(&mut *tx)
        .await?;
    let name = next_copy_name(&source.name, &taken);
    let copy_id = queries::insert_type(
        &mut tx,
        &AuditStamp::for_user(user),
        &name,
        source.description.as_deref(),
        false,
        &selections,
    )
    .await?;
    tx.commit().await?;
    queries::summary(&mut *db.acquire().await?, copy_id).await
}

/// `PUT /api/onboarding/types/{id}/archived`: restoring needs an enabled active template.
pub async fn set_archived(db: &PgPool, id: i32, is_archived: bool) -> AppResult<OnboardingTypeDto> {
    let mut conn = db.acquire().await?;
    if !is_archived {
        let has_enabled_template = sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM onboarding_type_templates x
                                JOIN onboarding_task_templates tt ON tt.id = x.template_id
                               WHERE x.type_id = t.id AND x.is_enabled AND tt.is_active) AS "exists!"
                 FROM onboarding_types t WHERE t.id = $1"#,
            id
        )
        .fetch_optional(&mut *conn)
        .await?;
        if has_enabled_template == Some(false) {
            return Err(AppError::business_rule_for(ACTIVE_NEEDS_TEMPLATE_MESSAGE, "IsArchived"));
        }
    }

    // A direct update skips the audit stamp: archive and restore must not move "last edited".
    let updated = sqlx::query!(
        "UPDATE onboarding_types SET is_archived = $2 WHERE id = $1",
        id,
        is_archived
    )
    .execute(&mut *conn)
    .await?
    .rows_affected();
    if updated == 0 {
        return Err(AppError::not_found(RESOURCE_NAME, id));
    }
    queries::summary(&mut conn, id).await
}
