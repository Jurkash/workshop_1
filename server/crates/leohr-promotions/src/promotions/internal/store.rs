//! Loading and saving `promotions` rows the way the C# `DbContext` did: soft-deleted rows are invisible, an
//! insert stamps every audit column, and a save writes only the columns that changed (EF change tracking, with
//! the element-wise comparers of the two JSON list columns) and stamps `updated_*` only then.

use chrono::{DateTime, Utc};
use leohr_core::audit::AuditStamp;
use leohr_core::entities::{CriterionOverride, PromotionEntity, PromotionStatus, Technology};
use leohr_core::json::JsonText;
use leohr_core::{AppError, AppResult};
use sqlx::PgConnection;

/// A promotion about to be inserted (C# `PromotionMapper.BuildPromotion`).
#[derive(Debug, Clone)]
pub struct NewPromotion {
    pub employee_id: String,
    pub from_role: String,
    pub to_role: String,
    pub technology: Technology,
    pub promotion_holder_id: String,
    pub level_start_date: Option<DateTime<Utc>>,
}

/// A promotion as the C# change tracker held it: the loaded values plus the current ones; [`Tracked::save`]
/// writes the difference.
#[derive(Debug, Clone)]
pub struct Tracked {
    original: PromotionEntity,
    current: PromotionEntity,
}

impl Tracked {
    /// Starts tracking a loaded (or just inserted) row.
    pub fn new(entity: PromotionEntity) -> Self {
        Self {
            original: entity.clone(),
            current: entity,
        }
    }

    /// C# `SaveChangesAsync`: see [`save`]. Returns whether anything was written.
    pub async fn save(&mut self, db: &mut PgConnection, stamp: &AuditStamp) -> AppResult<bool> {
        let wrote = save(db, stamp, &self.original, &mut self.current).await?;
        self.original = self.current.clone();
        Ok(wrote)
    }

    /// The current values.
    pub fn into_inner(self) -> PromotionEntity {
        self.current
    }
}

impl std::ops::Deref for Tracked {
    type Target = PromotionEntity;

    fn deref(&self) -> &PromotionEntity {
        &self.current
    }
}

impl std::ops::DerefMut for Tracked {
    fn deref_mut(&mut self) -> &mut PromotionEntity {
        &mut self.current
    }
}

/// C# `db.Promotions.FindAsync(id)` / `FirstOrDefaultAsync(p => p.Id == id)`.
pub async fn find(db: &mut PgConnection, id: i32) -> AppResult<Option<PromotionEntity>> {
    Ok(sqlx::query_as!(
        PromotionEntity,
        r#"SELECT id, employee_id, from_role, to_role, status AS "status: PromotionStatus", created_at, updated_at,
                  technology AS "technology: Technology", reference_date,
                  approved_criteria_labels AS "approved_criteria_labels: JsonText<Vec<String>>",
                  promotion_holder_id, level_start_date, criteria_verified_at, promotion_criteria_id, is_deleted,
                  hr_manager, criteria_overrides AS "criteria_overrides: JsonText<Vec<CriterionOverride>>",
                  exception_note, created_by_id, updated_by, email_sent_at, ready_email_sent_at
             FROM promotions
            WHERE id = $1 AND NOT is_deleted"#,
        id
    )
    .fetch_optional(db)
    .await?)
}

/// C# `PromotionData.LoadOpenPromotion`: the employee's `InProgress`/`Ready` promotion (at most one).
pub async fn find_open_for(db: &mut PgConnection, employee_id: &str) -> AppResult<Option<PromotionEntity>> {
    Ok(sqlx::query_as!(
        PromotionEntity,
        r#"SELECT id, employee_id, from_role, to_role, status AS "status: PromotionStatus", created_at, updated_at,
                  technology AS "technology: Technology", reference_date,
                  approved_criteria_labels AS "approved_criteria_labels: JsonText<Vec<String>>",
                  promotion_holder_id, level_start_date, criteria_verified_at, promotion_criteria_id, is_deleted,
                  hr_manager, criteria_overrides AS "criteria_overrides: JsonText<Vec<CriterionOverride>>",
                  exception_note, created_by_id, updated_by, email_sent_at, ready_email_sent_at
             FROM promotions
            WHERE employee_id = $1 AND status IN ('InProgress', 'Ready') AND NOT is_deleted
            ORDER BY id
            LIMIT 1"#,
        employee_id
    )
    .fetch_optional(db)
    .await?)
}

/// C# `PromotionData.GetLastSuccessfulPromotion`: the employee's latest sent promotion other than `exclude_id`.
pub async fn last_sent(
    db: &mut PgConnection,
    employee_id: &str,
    exclude_id: i32,
) -> AppResult<Option<PromotionEntity>> {
    Ok(sqlx::query_as!(
        PromotionEntity,
        r#"SELECT id, employee_id, from_role, to_role, status AS "status: PromotionStatus", created_at, updated_at,
                  technology AS "technology: Technology", reference_date,
                  approved_criteria_labels AS "approved_criteria_labels: JsonText<Vec<String>>",
                  promotion_holder_id, level_start_date, criteria_verified_at, promotion_criteria_id, is_deleted,
                  hr_manager, criteria_overrides AS "criteria_overrides: JsonText<Vec<CriterionOverride>>",
                  exception_note, created_by_id, updated_by, email_sent_at, ready_email_sent_at
             FROM promotions
            WHERE employee_id = $1 AND id <> $2 AND status = 'Sent' AND NOT is_deleted
            ORDER BY COALESCE(reference_date, created_at) DESC, id DESC
            LIMIT 1"#,
        employee_id,
        exclude_id
    )
    .fetch_optional(db)
    .await?)
}

/// C# `PromotionData.HasOpenPromotion`.
pub async fn has_open(db: &mut PgConnection, employee_id: &str) -> AppResult<bool> {
    Ok(sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM promotions
                           WHERE employee_id = $1 AND status IN ('InProgress', 'Ready') AND NOT is_deleted) AS "x!""#,
        employee_id
    )
    .fetch_one(db)
    .await?)
}

/// Inserts a new `InProgress` promotion, stamped like an EF `Added` entity. The raw error is returned so the
/// caller can tell the open-promotion unique index apart.
pub async fn insert(
    db: &mut PgConnection,
    stamp: &AuditStamp,
    new: &NewPromotion,
) -> Result<PromotionEntity, sqlx::Error> {
    let id = sqlx::query_scalar!(
        "INSERT INTO promotions (employee_id, from_role, to_role, status, created_at, updated_at, technology,
                                 approved_criteria_labels, promotion_holder_id, level_start_date, is_deleted,
                                 criteria_overrides, created_by_id, updated_by)
         VALUES ($1, $2, $3, 'InProgress', $4, $4, $5, '[]', $6, $7, false, '[]', $8, $9)
         RETURNING id",
        new.employee_id,
        new.from_role,
        new.to_role,
        stamp.at,
        new.technology.as_str(),
        new.promotion_holder_id,
        new.level_start_date,
        stamp.user_id.as_deref(),
        stamp.user_id.as_deref(),
    )
    .fetch_one(db)
    .await?;
    Ok(PromotionEntity {
        id,
        employee_id: new.employee_id.clone(),
        from_role: new.from_role.clone(),
        to_role: new.to_role.clone(),
        status: PromotionStatus::InProgress,
        created_at: stamp.at,
        updated_at: Some(stamp.at),
        technology: new.technology,
        reference_date: None,
        approved_criteria_labels: JsonText(Vec::new()),
        promotion_holder_id: new.promotion_holder_id.clone(),
        level_start_date: new.level_start_date,
        criteria_verified_at: None,
        promotion_criteria_id: None,
        is_deleted: false,
        hr_manager: None,
        criteria_overrides: JsonText(Vec::new()),
        exception_note: None,
        created_by_id: stamp.user_id.clone(),
        updated_by: stamp.user_id.clone(),
        email_sent_at: None,
        ready_email_sent_at: None,
    })
}

/// C# `SaveChangesAsync` for one tracked promotion: writes the columns that differ between `before` and `after`
/// and stamps `updated_at`/`updated_by`; nothing at all when nothing changed. Returns whether it wrote.
async fn save(
    db: &mut PgConnection,
    stamp: &AuditStamp,
    before: &PromotionEntity,
    after: &mut PromotionEntity,
) -> AppResult<bool> {
    let labels = before.approved_criteria_labels != after.approved_criteria_labels;
    let overrides = before.criteria_overrides != after.criteria_overrides;
    let changed = [
        before.to_role != after.to_role,
        before.status != after.status,
        before.reference_date != after.reference_date,
        labels,
        before.promotion_holder_id != after.promotion_holder_id,
        before.criteria_verified_at != after.criteria_verified_at,
        before.promotion_criteria_id != after.promotion_criteria_id,
        before.hr_manager != after.hr_manager,
        overrides,
        before.email_sent_at != after.email_sent_at,
    ];
    if !changed.contains(&true) {
        return Ok(false);
    }
    let labels_text = JsonText::to_db(&after.approved_criteria_labels.0).map_err(AppError::internal)?;
    let overrides_text = JsonText::to_db(&after.criteria_overrides.0).map_err(AppError::internal)?;
    sqlx::query!(
        "UPDATE promotions SET
             to_role = CASE WHEN $2 THEN $3 ELSE to_role END,
             status = CASE WHEN $4 THEN $5 ELSE status END,
             reference_date = CASE WHEN $6 THEN $7 ELSE reference_date END,
             approved_criteria_labels = CASE WHEN $8 THEN $9 ELSE approved_criteria_labels END,
             promotion_holder_id = CASE WHEN $10 THEN $11 ELSE promotion_holder_id END,
             criteria_verified_at = CASE WHEN $12 THEN $13 ELSE criteria_verified_at END,
             promotion_criteria_id = CASE WHEN $14 THEN $15 ELSE promotion_criteria_id END,
             hr_manager = CASE WHEN $16 THEN $17 ELSE hr_manager END,
             criteria_overrides = CASE WHEN $18 THEN $19 ELSE criteria_overrides END,
             email_sent_at = CASE WHEN $20 THEN $21 ELSE email_sent_at END,
             updated_at = $22,
             updated_by = $23
         WHERE id = $1",
        after.id,
        changed[0],
        after.to_role,
        changed[1],
        after.status.as_str(),
        changed[2],
        after.reference_date,
        changed[3],
        labels_text,
        changed[4],
        after.promotion_holder_id,
        changed[5],
        after.criteria_verified_at,
        changed[6],
        after.promotion_criteria_id,
        changed[7],
        after.hr_manager,
        changed[8],
        overrides_text,
        changed[9],
        after.email_sent_at,
        stamp.at,
        stamp.user_id.as_deref(),
    )
    .execute(db)
    .await?;
    after.updated_at = Some(stamp.at);
    after.updated_by.clone_from(&stamp.user_id);
    Ok(true)
}

/// C# `PromotionData.GetLevelStartDate`: the employee's level start from `employee_extensions`, if any.
pub async fn level_start_date(db: &mut PgConnection, employee_id: &str) -> AppResult<Option<DateTime<Utc>>> {
    Ok(sqlx::query_scalar!(
        "SELECT level_start_date FROM employee_extensions WHERE employee_id = $1",
        employee_id
    )
    .fetch_optional(db)
    .await?
    .flatten())
}
