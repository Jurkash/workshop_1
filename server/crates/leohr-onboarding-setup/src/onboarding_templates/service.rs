//! Use cases of the `OnboardingTemplates` slice (C# `OnboardingTemplatesService`), one function per C# method.

use leohr_core::audit::AuditStamp;
use leohr_core::auth::CurrentUser;
use leohr_core::db::{ONBOARDING_TEMPLATE_TITLE_INDEX, is_unique_violation};
use leohr_core::employees::EmployeeLookup;
use leohr_core::entities::{OnboardingPhase, TemplateAppliesTo, TemplateFieldType};
use leohr_core::onboarding::{AffectedTypeDto, ResponsibleRoleOptionDto, find_role, positions};
use leohr_core::{AppError, AppResult, AppState, NoContent};
use sqlx::PgConnection;

use super::dto::{MilestoneOptionDto, OnboardingTemplateDto, SaveTemplateRequest};
use super::internal::{apply, load};
use crate::text::clean;

const RESOURCE_NAME: &str = "Onboarding task template";

/// `GET /api/onboarding/templates`: every template by id.
pub async fn get_all(state: &AppState, lookup: &EmployeeLookup) -> AppResult<Vec<OnboardingTemplateDto>> {
    let loaded = load::load(&mut *state.db.acquire().await?, None).await?;
    let names = load::editor_names(lookup, &loaded).await;
    Ok(load::to_dtos(loaded, &names))
}

/// `GET /api/onboarding/templates/{id}`.
pub async fn get_by_id(state: &AppState, lookup: &EmployeeLookup, id: i32) -> AppResult<OnboardingTemplateDto> {
    let loaded = load::load(&mut *state.db.acquire().await?, Some(id)).await?;
    let names = load::editor_names(lookup, &loaded).await;
    load::to_dtos(loaded, &names)
        .into_iter()
        .next()
        .ok_or_else(|| AppError::not_found(RESOURCE_NAME, id))
}

/// `POST /api/onboarding/templates`: a new active template.
pub async fn create(
    state: &AppState,
    lookup: &EmployeeLookup,
    user: &CurrentUser,
    request: SaveTemplateRequest,
) -> AppResult<OnboardingTemplateDto> {
    validate(&request)?;
    let mut tx = state.db.begin().await?;
    check_milestone(&mut tx, request.milestone_id).await?;
    let title = request.trimmed_title();
    if title_taken_in_phase(&mut tx, &title, request.phase, None).await? {
        return Err(duplicate_title(&title));
    }
    apply::check_ids(&[], request.fields.as_deref().unwrap_or_default())?;

    let stamp = AuditStamp::for_user(user);
    let id = sqlx::query_scalar!(
        "INSERT INTO onboarding_task_templates
                (title, phase, milestone_id, responsible_role_key, description, due_offset_days, due_direction,
                 due_anchor, applies_to, is_active, created_at, created_by_id, updated_at, updated_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, true, $10, $11, $10, $11) RETURNING id",
        title,
        request.phase.as_str(),
        request.milestone_id,
        request.responsible_role_key.as_deref(),
        clean(request.description.as_deref()),
        request.due_offset_days,
        request.due_direction.as_str(),
        request.due_anchor.as_str(),
        request.applies_to.as_str(),
        stamp.at,
        stamp.user_id.as_deref(),
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| title_conflict(e, &title))?;
    apply::write_children(&mut tx, id, &request).await?;
    tx.commit().await?;
    get_by_id(state, lookup, id).await
}

/// `PUT /api/onboarding/templates/{id}`: every save moves "last edited", child-only edits included.
pub async fn update(
    state: &AppState,
    lookup: &EmployeeLookup,
    user: &CurrentUser,
    id: i32,
    request: SaveTemplateRequest,
) -> AppResult<OnboardingTemplateDto> {
    validate(&request)?;
    let mut tx = state.db.begin().await?;
    check_milestone(&mut tx, request.milestone_id).await?;
    let loaded = load::load(&mut tx, Some(id)).await?;
    let Some(template) = loaded.templates.first() else {
        return Err(AppError::not_found(RESOURCE_NAME, id));
    };
    let title = request.trimmed_title();
    // Titles are unique among active templates only; SetStatus re-checks on reactivation.
    if template.is_active && title_taken_in_phase(&mut tx, &title, request.phase, Some(id)).await? {
        return Err(duplicate_title(&title));
    }
    apply::check_ids(&loaded.field_ids(id), request.fields.as_deref().unwrap_or_default())?;

    let stamp = AuditStamp::for_user(user);
    sqlx::query!(
        "UPDATE onboarding_task_templates
            SET title = $2, phase = $3, milestone_id = $4, responsible_role_key = $5, description = $6,
                due_offset_days = $7, due_direction = $8, due_anchor = $9, applies_to = $10,
                updated_at = $11, updated_by = $12
          WHERE id = $1",
        id,
        title,
        request.phase.as_str(),
        request.milestone_id,
        request.responsible_role_key.as_deref(),
        clean(request.description.as_deref()),
        request.due_offset_days,
        request.due_direction.as_str(),
        request.due_anchor.as_str(),
        request.applies_to.as_str(),
        stamp.at,
        stamp.user_id.as_deref(),
    )
    .execute(&mut *tx)
    .await
    .map_err(|e| title_conflict(e, &title))?;
    apply::write_children(&mut tx, id, &request).await?;
    tx.commit().await?;
    get_by_id(state, lookup, id).await
}

/// `PUT /api/onboarding/templates/{id}/status`: deactivating archives the types it would leave empty.
pub async fn set_status(
    state: &AppState,
    lookup: &EmployeeLookup,
    user: &CurrentUser,
    id: i32,
    is_active: bool,
) -> AppResult<OnboardingTemplateDto> {
    let mut tx = state.db.begin().await?;
    let template = sqlx::query!(
        r#"SELECT title, phase AS "phase: OnboardingPhase", is_active FROM onboarding_task_templates WHERE id = $1"#,
        id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::not_found(RESOURCE_NAME, id))?;
    let reactivation_conflict = || {
        AppError::business_rule_for(
            format!(
                "Another active template in this phase is already called '{}'. Rename it before reactivating.",
                template.title
            ),
            "Title",
        )
    };

    // Titles are unique among active templates only, so reactivating can collide with a newer one.
    if is_active
        && !template.is_active
        && title_taken_in_phase(&mut tx, &template.title, template.phase, Some(id)).await?
    {
        return Err(reactivation_conflict());
    }
    // Archive before the flag flips: the types are found while this template still counts.
    if !is_active && template.is_active {
        state
            .ports
            .onboarding_type_archive
            .archive_types_left_empty_by(&mut tx, id)
            .await?;
    }
    if is_active != template.is_active {
        let stamp = AuditStamp::for_user(user);
        sqlx::query!(
            "UPDATE onboarding_task_templates SET is_active = $2, updated_at = $3, updated_by = $4 WHERE id = $1",
            id,
            is_active,
            stamp.at,
            stamp.user_id.as_deref(),
        )
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            if is_unique_violation(&e, ONBOARDING_TEMPLATE_TITLE_INDEX) {
                reactivation_conflict()
            } else {
                e.into()
            }
        })?;
    }
    tx.commit().await?;
    get_by_id(state, lookup, id).await
}

/// `DELETE /api/onboarding/templates/{id}`.
pub async fn delete(state: &AppState, id: i32) -> AppResult<NoContent> {
    let mut tx = state.db.begin().await?;
    if !template_exists(&mut tx, id).await? {
        return Err(AppError::not_found(RESOURCE_NAME, id));
    }
    // The delete cascades to the types' selections, so find the types it would empty first.
    state
        .ports
        .onboarding_type_archive
        .archive_types_left_empty_by(&mut tx, id)
        .await?;
    sqlx::query!("DELETE FROM onboarding_task_templates WHERE id = $1", id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(NoContent)
}

/// `GET /api/onboarding/templates/{id}/archive-impact`: the active types archiving it would leave empty.
pub async fn get_archive_impact(state: &AppState, id: i32) -> AppResult<Vec<AffectedTypeDto>> {
    let mut conn = state.db.acquire().await?;
    if !template_exists(&mut conn, id).await? {
        return Err(AppError::not_found(RESOURCE_NAME, id));
    }
    state
        .ports
        .onboarding_type_archive
        .types_left_empty_by(&mut conn, id)
        .await
}

/// `GET /api/onboarding/templates/milestones`.
pub async fn get_milestones(state: &AppState) -> AppResult<Vec<MilestoneOptionDto>> {
    let milestones = sqlx::query_as!(
        MilestoneOptionDto,
        "SELECT id, name FROM onboarding_milestones ORDER BY sort_order"
    )
    .fetch_all(&state.db)
    .await?;
    Ok(milestones)
}

/// `GET /api/onboarding/templates/person-restrictions`: the positions active employees hold.
pub async fn get_person_restriction_options(lookup: &EmployeeLookup) -> AppResult<Vec<ResponsibleRoleOptionDto>> {
    let employees = lookup.all().await?;
    Ok(positions(&employees)
        .into_iter()
        .map(|p| ResponsibleRoleOptionDto {
            key: p.clone(),
            name: p,
        })
        .collect())
}

/// C# `Validate`: rules DataAnnotations can't express.
fn validate(request: &SaveTemplateRequest) -> AppResult<()> {
    if let Some(key) = request.responsible_role_key.as_deref()
        && find_role(Some(key)).is_none()
    {
        return Err(AppError::business_rule_for(
            format!("Unknown responsible role '{key}'."),
            "ResponsibleRoleKey",
        ));
    }
    if request.applies_to == TemplateAppliesTo::Optional && request.suggested_for.as_deref().is_none_or(<[_]>::is_empty)
    {
        return Err(AppError::business_rule_for(
            "An optional template needs at least one suggested level.",
            "SuggestedFor",
        ));
    }
    for field in request.fields.as_deref().unwrap_or_default() {
        if field.field_type == TemplateFieldType::Checklist
            && field.checklist_items.as_deref().is_none_or(<[_]>::is_empty)
        {
            return Err(AppError::business_rule_for(
                format!(
                    "Checklist field '{}' needs at least one item.",
                    field.label.as_deref().unwrap_or_default()
                ),
                "ChecklistItems",
            ));
        }
    }
    Ok(())
}

async fn check_milestone(db: &mut PgConnection, milestone_id: i32) -> AppResult<()> {
    let exists = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM onboarding_milestones WHERE id = $1) AS "exists!""#,
        milestone_id
    )
    .fetch_one(db)
    .await?;
    if exists {
        Ok(())
    } else {
        Err(AppError::business_rule_for("Unknown milestone.", "MilestoneId"))
    }
}

async fn template_exists(db: &mut PgConnection, id: i32) -> AppResult<bool> {
    let exists = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM onboarding_task_templates WHERE id = $1) AS "exists!""#,
        id
    )
    .fetch_one(db)
    .await?;
    Ok(exists)
}

/// Whether another active template of the phase has this title (trimmed, case-insensitive).
async fn title_taken_in_phase(
    db: &mut PgConnection,
    title: &str,
    phase: OnboardingPhase,
    exclude_template_id: Option<i32>,
) -> AppResult<bool> {
    let taken = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM onboarding_task_templates
                           WHERE is_active AND phase = $2 AND ($3::int IS NULL OR id <> $3)
                             AND lower(title) = lower($1)) AS "taken!""#,
        title.trim(),
        phase.as_str(),
        exclude_template_id
    )
    .fetch_one(db)
    .await?;
    Ok(taken)
}

fn duplicate_title(title: &str) -> AppError {
    AppError::duplicate_resource(RESOURCE_NAME, title.trim(), Some("Title"))
}

/// A title race lost to a concurrent save is the same 409 the up-front check gives.
fn title_conflict(error: sqlx::Error, title: &str) -> AppError {
    if is_unique_violation(&error, ONBOARDING_TEMPLATE_TITLE_INDEX) {
        duplicate_title(title)
    } else {
        error.into()
    }
}
