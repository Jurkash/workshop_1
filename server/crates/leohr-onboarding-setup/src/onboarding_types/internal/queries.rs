//! Reads and writes of `onboarding_types` / `onboarding_type_templates` shared by several use cases.

use leohr_core::audit::AuditStamp;
use leohr_core::db::{ONBOARDING_TYPE_NAME_INDEX, is_unique_violation};
use leohr_core::{AppError, AppResult};
use sqlx::PgConnection;

use super::super::dto::{OnboardingTypeDto, SaveTypeRequest, TypeTemplateSelectionDto};

pub(crate) const RESOURCE_NAME: &str = "Onboarding type";
const TYPE_NEEDS_TEMPLATE_MESSAGE: &str = "A type needs at least one enabled template.";

/// C# `ToDto`: every type (`id = None`, archived last, newest edit first) or one type.
pub(crate) async fn summaries(db: &mut PgConnection, id: Option<i32>) -> AppResult<Vec<OnboardingTypeDto>> {
    let types = sqlx::query_as!(
        OnboardingTypeDto,
        r#"SELECT t.id, t.name, t.description, t.is_archived,
                  (SELECT count(*) FROM onboarding_type_templates x
                     JOIN onboarding_task_templates tt ON tt.id = x.template_id
                    WHERE x.type_id = t.id AND x.is_enabled AND tt.is_active)::int AS "enabled_template_count!",
                  (SELECT count(*) FROM onboarding_flows f WHERE f.onboarding_type_id = t.id)::int AS "flow_count!",
                  t.updated_at AS last_edited_at
             FROM onboarding_types t
            WHERE $1::int IS NULL OR t.id = $1
            ORDER BY t.is_archived, t.updated_at DESC"#,
        id
    )
    .fetch_all(&mut *db)
    .await?;
    Ok(types)
}

/// C# `GetSummary`: the type's list entry, or 404.
pub(crate) async fn summary(db: &mut PgConnection, id: i32) -> AppResult<OnboardingTypeDto> {
    summaries(db, Some(id))
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| AppError::not_found(RESOURCE_NAME, id))
}

/// The type's saved selection, by template id.
pub(crate) async fn selections(db: &mut PgConnection, type_id: i32) -> AppResult<Vec<TypeTemplateSelectionDto>> {
    let rows = sqlx::query_as!(
        TypeTemplateSelectionDto,
        "SELECT template_id, is_enabled FROM onboarding_type_templates WHERE type_id = $1 ORDER BY template_id",
        type_id
    )
    .fetch_all(&mut *db)
    .await?;
    Ok(rows)
}

/// C# `Validate`: unique name (case-insensitive, other types only), each template once, every template exists,
/// at least one enabled active template.
pub(crate) async fn validate(
    db: &mut PgConnection,
    request: &SaveTypeRequest,
    except_id: Option<i32>,
) -> AppResult<()> {
    let name = request.trimmed_name();
    let taken = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM onboarding_types
                           WHERE ($2::int IS NULL OR id <> $2) AND lower(name) = lower($1)) AS "taken!""#,
        name,
        except_id
    )
    .fetch_one(&mut *db)
    .await?;
    if taken {
        return Err(AppError::duplicate_resource(RESOURCE_NAME, &name, Some("Name")));
    }

    let template_ids: Vec<i32> = request.selections().iter().map(|t| t.template_id).collect();
    let mut distinct = template_ids.clone();
    distinct.sort_unstable();
    distinct.dedup();
    if distinct.len() != template_ids.len() {
        return Err(AppError::business_rule_for(
            "A template can be added to a type only once.",
            "Templates",
        ));
    }

    let existing = sqlx::query_scalar!(
        r#"SELECT count(*)::int AS "count!" FROM onboarding_task_templates WHERE id = ANY($1)"#,
        &template_ids[..]
    )
    .fetch_one(&mut *db)
    .await?;
    if usize::try_from(existing).ok() != Some(template_ids.len()) {
        return Err(AppError::business_rule_for(
            "One or more templates do not exist.",
            "Templates",
        ));
    }

    let enabled_ids: Vec<i32> = request
        .selections()
        .iter()
        .filter(|t| t.is_enabled)
        .map(|t| t.template_id)
        .collect();
    let has_active_enabled = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM onboarding_task_templates WHERE is_active AND id = ANY($1)) AS "exists!""#,
        &enabled_ids[..]
    )
    .fetch_one(&mut *db)
    .await?;
    if !has_active_enabled {
        return Err(AppError::business_rule_for(TYPE_NEEDS_TEMPLATE_MESSAGE, "Templates"));
    }
    Ok(())
}

/// Inserts a type with its selection (one unit of work, like one `SaveChangesAsync`); returns its id.
pub(crate) async fn insert_type(
    db: &mut PgConnection,
    stamp: &AuditStamp,
    name: &str,
    description: Option<&str>,
    is_archived: bool,
    selections: &[TypeTemplateSelectionDto],
) -> AppResult<i32> {
    let id = sqlx::query_scalar!(
        "INSERT INTO onboarding_types (name, description, is_archived, created_at, created_by_id, updated_at, updated_by)
         VALUES ($1, $2, $3, $4, $5, $4, $5) RETURNING id",
        name,
        description,
        is_archived,
        stamp.at,
        stamp.user_id.as_deref(),
    )
    .fetch_one(&mut *db)
    .await
    .map_err(|e| name_conflict(e, name))?;
    upsert_selections(db, id, selections).await?;
    Ok(id)
}

/// Adds or updates the type's links to `selections` (existing links not listed are left alone).
pub(crate) async fn upsert_selections(
    db: &mut PgConnection,
    type_id: i32,
    selections: &[TypeTemplateSelectionDto],
) -> AppResult<()> {
    let template_ids: Vec<i32> = selections.iter().map(|t| t.template_id).collect();
    let enabled: Vec<bool> = selections.iter().map(|t| t.is_enabled).collect();
    sqlx::query!(
        "INSERT INTO onboarding_type_templates (type_id, template_id, is_enabled)
         SELECT $1, s.template_id, s.is_enabled FROM UNNEST($2::int[], $3::bool[]) AS s(template_id, is_enabled)
         ON CONFLICT (type_id, template_id) DO UPDATE SET is_enabled = EXCLUDED.is_enabled",
        type_id,
        &template_ids[..],
        &enabled[..],
    )
    .execute(&mut *db)
    .await?;
    Ok(())
}

/// A unique-name race lost to a concurrent save is the same 409 the up-front check gives.
pub(crate) fn name_conflict(error: sqlx::Error, name: &str) -> AppError {
    if is_unique_violation(&error, ONBOARDING_TYPE_NAME_INDEX) {
        AppError::duplicate_resource(RESOURCE_NAME, name, Some("Name"))
    } else {
        error.into()
    }
}
