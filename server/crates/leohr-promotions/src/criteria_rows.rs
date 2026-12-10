//! `promotion_criteria` rows with their required activity (C# `.Include(c => c.RequiredActivity)`), shared by the
//! `promotions` and `promotion_criteria` slices like C# `Shared/PromotionCriteria`. Reads only.

use leohr_core::AppResult;
use leohr_core::entities::{EnglishLevel, KeRequirement, PromotionCriteriaEntity, Seniority, SubLevel, Technology};
use leohr_core::promotions::PromotionCriteriaDto;
use sqlx::PgConnection;

/// A criteria row joined with the name of its required activity.
#[derive(Debug, Clone)]
pub struct CriteriaRow {
    pub entity: PromotionCriteriaEntity,
    pub required_activity_name: Option<String>,
}

impl CriteriaRow {
    /// C# `PromotionCriteriaDto.From`.
    pub fn to_dto(&self) -> PromotionCriteriaDto {
        let required = self
            .entity
            .required_activity_id
            .zip(self.required_activity_name.clone());
        PromotionCriteriaDto::from_entity(&self.entity, required)
    }
}

struct Row {
    id: i32,
    technology: Technology,
    seniority: Seniority,
    sub_level: SubLevel,
    required_experience: Option<String>,
    english_level: EnglishLevel,
    ke_required: KeRequirement,
    activities_score: Option<i32>,
    is_active: bool,
    created_at: chrono::DateTime<chrono::Utc>,
    updated_at: chrono::DateTime<chrono::Utc>,
    work_experience_from_months: Option<i32>,
    work_experience_to_months: Option<i32>,
    required_activity_id: Option<i32>,
    required_activity_name: Option<String>,
}

impl From<Row> for CriteriaRow {
    fn from(r: Row) -> Self {
        Self {
            entity: PromotionCriteriaEntity {
                id: r.id,
                technology: r.technology,
                seniority: r.seniority,
                sub_level: r.sub_level,
                required_experience: r.required_experience,
                english_level: r.english_level,
                ke_required: r.ke_required,
                activities_score: r.activities_score,
                is_active: r.is_active,
                created_at: r.created_at,
                updated_at: r.updated_at,
                work_experience_from_months: r.work_experience_from_months,
                work_experience_to_months: r.work_experience_to_months,
                required_activity_id: r.required_activity_id,
            },
            required_activity_name: r.required_activity_name,
        }
    }
}

/// One criteria by id, active or not.
pub async fn by_id(db: &mut PgConnection, id: i32) -> AppResult<Option<CriteriaRow>> {
    let row = sqlx::query_as!(
        Row,
        r#"SELECT c.id, c.technology AS "technology: Technology", c.seniority AS "seniority: Seniority",
                  c.sub_level AS "sub_level: SubLevel", c.required_experience,
                  c.english_level AS "english_level: EnglishLevel", c.ke_required AS "ke_required: KeRequirement",
                  c.activities_score, c.is_active, c.created_at, c.updated_at, c.work_experience_from_months,
                  c.work_experience_to_months, c.required_activity_id, a.name AS "required_activity_name?"
             FROM promotion_criteria c
             LEFT JOIN activities a ON a.id = c.required_activity_id
            WHERE c.id = $1"#,
        id
    )
    .fetch_optional(db)
    .await?;
    Ok(row.map(Into::into))
}

/// Criteria filtered like C# `PromotionCriteriaService.GetAll` (unsorted).
pub async fn list(
    db: &mut PgConnection,
    technology: Option<Technology>,
    include_inactive: bool,
) -> AppResult<Vec<CriteriaRow>> {
    let rows = sqlx::query_as!(
        Row,
        r#"SELECT c.id, c.technology AS "technology: Technology", c.seniority AS "seniority: Seniority",
                  c.sub_level AS "sub_level: SubLevel", c.required_experience,
                  c.english_level AS "english_level: EnglishLevel", c.ke_required AS "ke_required: KeRequirement",
                  c.activities_score, c.is_active, c.created_at, c.updated_at, c.work_experience_from_months,
                  c.work_experience_to_months, c.required_activity_id, a.name AS "required_activity_name?"
             FROM promotion_criteria c
             LEFT JOIN activities a ON a.id = c.required_activity_id
            WHERE ($1 OR c.is_active) AND ($2::text IS NULL OR c.technology = $2)"#,
        include_inactive,
        technology.map(Technology::as_str)
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(Into::into).collect())
}

/// The active criteria of one level, if any (the unique index allows one).
pub async fn active_for_level(
    db: &mut PgConnection,
    technology: Technology,
    seniority: Seniority,
    sub_level: SubLevel,
) -> AppResult<Option<CriteriaRow>> {
    let row = sqlx::query_as!(
        Row,
        r#"SELECT c.id, c.technology AS "technology: Technology", c.seniority AS "seniority: Seniority",
                  c.sub_level AS "sub_level: SubLevel", c.required_experience,
                  c.english_level AS "english_level: EnglishLevel", c.ke_required AS "ke_required: KeRequirement",
                  c.activities_score, c.is_active, c.created_at, c.updated_at, c.work_experience_from_months,
                  c.work_experience_to_months, c.required_activity_id, a.name AS "required_activity_name?"
             FROM promotion_criteria c
             LEFT JOIN activities a ON a.id = c.required_activity_id
            WHERE c.is_active AND c.technology = $1 AND c.seniority = $2 AND c.sub_level = $3
            ORDER BY c.id
            LIMIT 1"#,
        technology.as_str(),
        seniority.as_str(),
        sub_level.as_str()
    )
    .fetch_optional(db)
    .await?;
    Ok(row.map(Into::into))
}
