//! The activity catalogue (C# `ActivitiesService`). `activities` is not an audited table: it keeps its own
//! `created_at`/`updated_at`.

use std::collections::HashSet;

use chrono::{DateTime, Utc};
use leohr_core::audit::AuditStamp;
use leohr_core::auth::CurrentUser;
use leohr_core::entities::{ActivityCategory, ActivityEntity, ActivityPeriod, EditMode, Technology};
use leohr_core::{AppError, AppResult, AppState};
use sqlx::PgConnection;

use super::dto::{ActivityDto, CategorizedActivity, CreateActivityRequest, UpdateActivityRequest};

const ACTIVITY: &str = "Activity";
const IN_USE_BY_CRITERIA_MESSAGE: &str = "This activity is required by one or more promotion criteria and cannot be deactivated. Update those criteria first.";

/// Activities by category, then id; active only unless `include_inactive`; optionally of one category.
pub async fn get_all(state: &AppState, category: Option<&str>, include_inactive: bool) -> AppResult<Vec<ActivityDto>> {
    let mut conn = state.db.acquire().await?;
    let category = category.and_then(parse_category);
    let activities = list(&mut conn, include_inactive, category.as_deref()).await?;
    let requirement_ids = requirement_activity_ids(&mut conn).await?;
    Ok(activities
        .iter()
        .map(|a| ActivityDto::new(a, requirement_ids.contains(&a.id)))
        .collect())
}

/// Active activities grouped by category (groups in category order).
pub async fn get_grouped(state: &AppState) -> AppResult<Vec<CategorizedActivity>> {
    let mut conn = state.db.acquire().await?;
    let activities = list(&mut conn, false, None).await?;
    let requirement_ids = requirement_activity_ids(&mut conn).await?;
    let mut groups: Vec<CategorizedActivity> = Vec::new();
    for a in &activities {
        let dto = ActivityDto::new(a, requirement_ids.contains(&a.id));
        match groups.iter_mut().find(|g| g.category == dto.category) {
            Some(group) => group.activities.push(dto),
            None => groups.push(CategorizedActivity {
                category: dto.category.clone(),
                activities: vec![dto],
            }),
        }
    }
    Ok(groups)
}

/// One activity, active or not.
pub async fn get_by_id(state: &AppState, id: i32) -> AppResult<ActivityDto> {
    let mut conn = state.db.acquire().await?;
    let activity = find(&mut conn, id).await?;
    let used = is_used_by_criteria(&mut conn, id).await?;
    Ok(ActivityDto::new(&activity, used))
}

/// Adds an activity; the name must be unique among active ones.
pub async fn create(state: &AppState, request: CreateActivityRequest) -> AppResult<ActivityDto> {
    let mut conn = state.db.acquire().await?;
    let name = request.name.as_deref().unwrap_or_default();
    if name_taken(&mut conn, name, None).await? {
        return Err(duplicate_name_error(name));
    }
    let activity = insert(&mut conn, &request, leohr_core::time::utc_now()).await?;
    Ok(ActivityDto::new(&activity, false))
}

/// `Hard` edits the activity in place; `Soft` (default) preserves history: the activity is deactivated, a new
/// version takes its place and the open records move to it.
pub async fn update(
    state: &AppState,
    user: &CurrentUser,
    id: i32,
    request: UpdateActivityRequest,
    mode: EditMode,
) -> AppResult<ActivityDto> {
    let stamp = AuditStamp::for_user(user);
    let mut tx = state.db.begin().await?;
    let existing = find(&mut tx, id).await?;
    let name = request.name.as_deref().unwrap_or_default();
    if name_taken(&mut tx, name, Some(id)).await? {
        return Err(duplicate_name_error(name));
    }

    // Hard edit updates the existing row, so FK references remain valid.
    if mode == EditMode::Hard {
        let updated = sqlx::query_as!(
            ActivityEntity,
            r#"UPDATE activities
               SET category = $2, name = $3, within_period = $4, technology = $5, points = $6, updated_at = $7
               WHERE id = $1
               RETURNING id, category AS "category: ActivityCategory", name,
                         within_period AS "within_period: ActivityPeriod", points, is_active, created_at, updated_at,
                         technology AS "technology: Technology""#,
            existing.id,
            request.category.as_str(),
            name.trim(),
            request.within_period.as_str(),
            request.technology.map(|t| t.as_str()),
            request.points,
            stamp.at,
        )
        .fetch_one(&mut *tx)
        .await?;
        let used = is_used_by_criteria(&mut tx, id).await?;
        tx.commit().await?;
        return Ok(ActivityDto::new(&updated, used));
    }

    if is_used_by_criteria(&mut tx, id).await? {
        return Err(AppError::business_rule(IN_USE_BY_CRITERIA_MESSAGE));
    }
    set_active(&mut tx, id, false, stamp.at).await?;
    let new_version = insert(&mut tx, &request, stamp.at).await?;
    state
        .ports
        .activity_versions
        .move_open_records(&mut tx, &stamp, existing.id, new_version.id)
        .await?;
    tx.commit().await?;
    Ok(ActivityDto::new(&new_version, false))
}

/// Re-activates an activity unless an active one already has its name.
pub async fn reactivate(state: &AppState, id: i32) -> AppResult<ActivityDto> {
    let mut conn = state.db.acquire().await?;
    let activity = find(&mut conn, id).await?;
    if name_taken(&mut conn, &activity.name, Some(id)).await? {
        return Err(duplicate_name_error(&activity.name));
    }
    let activity = set_active(&mut conn, id, true, leohr_core::time::utc_now()).await?;
    let used = is_used_by_criteria(&mut conn, id).await?;
    Ok(ActivityDto::new(&activity, used))
}

/// Deactivates an activity that no active criteria requires.
pub async fn delete(state: &AppState, id: i32) -> AppResult<()> {
    let mut conn = state.db.acquire().await?;
    find(&mut conn, id).await?;
    if is_used_by_criteria(&mut conn, id).await? {
        return Err(AppError::business_rule(IN_USE_BY_CRITERIA_MESSAGE));
    }
    set_active(&mut conn, id, false, leohr_core::time::utc_now()).await?;
    Ok(())
}

/// C# `Enum.TryParse<ActivityCategory>` (case-sensitive): a member name or any number. An undefined number
/// filters on its digits and so matches nothing; anything else means no filter.
fn parse_category(text: &str) -> Option<String> {
    let text = text.trim();
    if let Some(category) = ActivityCategory::from_name(text) {
        return Some(category.as_str().to_owned());
    }
    let number: i32 = text.strip_prefix('+').unwrap_or(text).parse().ok()?;
    let member = usize::try_from(number).ok().and_then(|i| ActivityCategory::ALL.get(i));
    Some(member.map_or_else(|| number.to_string(), |c| c.as_str().to_owned()))
}

async fn list(db: &mut PgConnection, include_inactive: bool, category: Option<&str>) -> AppResult<Vec<ActivityEntity>> {
    let activities = sqlx::query_as!(
        ActivityEntity,
        r#"SELECT id, category AS "category: ActivityCategory", name,
                  within_period AS "within_period: ActivityPeriod", points, is_active, created_at, updated_at,
                  technology AS "technology: Technology"
           FROM activities
           WHERE ($1 OR is_active) AND ($2::text IS NULL OR category = $2)
           ORDER BY category, id"#,
        include_inactive,
        category,
    )
    .fetch_all(db)
    .await?;
    Ok(activities)
}

async fn find(db: &mut PgConnection, id: i32) -> AppResult<ActivityEntity> {
    sqlx::query_as!(
        ActivityEntity,
        r#"SELECT id, category AS "category: ActivityCategory", name,
                  within_period AS "within_period: ActivityPeriod", points, is_active, created_at, updated_at,
                  technology AS "technology: Technology"
           FROM activities WHERE id = $1"#,
        id
    )
    .fetch_optional(db)
    .await?
    .ok_or_else(|| AppError::not_found(ACTIVITY, id))
}

async fn insert(
    db: &mut PgConnection,
    request: &CreateActivityRequest,
    now: DateTime<Utc>,
) -> AppResult<ActivityEntity> {
    let activity = sqlx::query_as!(
        ActivityEntity,
        r#"INSERT INTO activities (category, name, within_period, technology, points, is_active, created_at, updated_at)
           VALUES ($1, $2, $3, $4, $5, true, $6, $6)
           RETURNING id, category AS "category: ActivityCategory", name,
                     within_period AS "within_period: ActivityPeriod", points, is_active, created_at, updated_at,
                     technology AS "technology: Technology""#,
        request.category.as_str(),
        request.name.as_deref().unwrap_or_default().trim(),
        request.within_period.as_str(),
        request.technology.map(|t| t.as_str()),
        request.points,
        now,
    )
    .fetch_one(db)
    .await?;
    Ok(activity)
}

async fn set_active(db: &mut PgConnection, id: i32, is_active: bool, now: DateTime<Utc>) -> AppResult<ActivityEntity> {
    let activity = sqlx::query_as!(
        ActivityEntity,
        r#"UPDATE activities SET is_active = $2, updated_at = $3 WHERE id = $1
           RETURNING id, category AS "category: ActivityCategory", name,
                     within_period AS "within_period: ActivityPeriod", points, is_active, created_at, updated_at,
                     technology AS "technology: Technology""#,
        id,
        is_active,
        now,
    )
    .fetch_one(db)
    .await?;
    Ok(activity)
}

// Npgsql translates C# Trim() to btrim(), which strips spaces only.
async fn name_taken(db: &mut PgConnection, name: &str, exclude_id: Option<i32>) -> AppResult<bool> {
    let normalized = name.trim().to_lowercase();
    let taken = sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1 FROM activities
               WHERE is_active AND ($2::int IS NULL OR id <> $2) AND lower(btrim(name)) = $1
           ) AS "exists!""#,
        normalized,
        exclude_id
    )
    .fetch_one(db)
    .await?;
    Ok(taken)
}

fn duplicate_name_error(name: &str) -> AppError {
    AppError::duplicate(format!("An activity named '{}' already exists.", name.trim()))
}

async fn is_used_by_criteria(db: &mut PgConnection, activity_id: i32) -> AppResult<bool> {
    let used = sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1 FROM promotion_criteria WHERE is_active AND required_activity_id = $1
           ) AS "exists!""#,
        activity_id
    )
    .fetch_one(db)
    .await?;
    Ok(used)
}

async fn requirement_activity_ids(db: &mut PgConnection) -> AppResult<HashSet<i32>> {
    let ids = sqlx::query_scalar!(
        r#"SELECT DISTINCT required_activity_id AS "id!"
           FROM promotion_criteria WHERE is_active AND required_activity_id IS NOT NULL"#
    )
    .fetch_all(db)
    .await?;
    Ok(ids.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::parse_category;

    #[test]
    fn category_filter_follows_enum_try_parse() {
        assert_eq!(parse_category("RnD").as_deref(), Some("RnD"));
        assert_eq!(parse_category("rnd"), None);
        assert_eq!(parse_category("0").as_deref(), Some("SelfCourses"));
        assert_eq!(parse_category("77").as_deref(), Some("77"));
        assert_eq!(parse_category("Unknown"), None);
    }
}
