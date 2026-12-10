//! Promotion types shared across slices (C# `Shared/Promotions/`, `Shared/PromotionCriteria/`).

use std::collections::HashMap;

use serde::Serialize;

use crate::email::{Recipient, RecipientRole};
use crate::employees::EmployeeLookup;
use crate::entities::PromotionCriteriaEntity;

/// The built-in promotion holder (C# `AppSettingsEntity.DefaultPromotionHolder`): a new settings row starts with it,
/// and promotions fall back to it when the saved default holder has left.
pub const DEFAULT_PROMOTION_HOLDER: &str = "sh";

/// What the knowledge-evaluation slice needs to know about a promotion (C# `PromotionKeInfo`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromotionKeInfo {
    /// The promoted employee.
    pub employee_id: String,
    /// The person who holds (handles) the promotion.
    pub promotion_holder_id: String,
    /// The promotion was sent (final).
    pub is_sent: bool,
    /// Its criteria require a knowledge evaluation.
    pub requires_ke: bool,
    /// "KE required" is already ticked.
    pub ke_ticked: bool,
}

/// The `PromotionHolder` role for emails: the holder when active, otherwise no entry
/// (C# `PromotionHolderRecipient.GetPromotionHolderRoleAsync`).
pub async fn promotion_holder_role(lookup: &EmployeeLookup, holder_id: &str) -> HashMap<RecipientRole, Recipient> {
    let holder = if holder_id.trim().is_empty() {
        None
    } else {
        lookup.get_by_id(holder_id).await
    };
    holder
        .map(|h| HashMap::from([(RecipientRole::PromotionHolder, crate::email::to_recipient(&h))]))
        .unwrap_or_default()
}

/// An activity a criteria requires (`{ id, name }`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequiredActivityDto {
    /// Activity id.
    pub id: i32,
    /// Activity name.
    pub name: String,
}

/// Promotion criteria as the API returns it (C# `PromotionCriteriaDto`); enums as their names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[allow(missing_docs)]
pub struct PromotionCriteriaDto {
    pub id: i32,
    pub technology: String,
    pub seniority: String,
    pub sub_level: String,
    pub work_experience_from_months: Option<i32>,
    pub work_experience_to_months: Option<i32>,
    pub required_experience: Option<String>,
    pub english_level: String,
    pub required_activity_id: Option<i32>,
    pub required_activity_name: Option<String>,
    pub ke_required: String,
    pub activities_score: Option<i32>,
    pub is_active: bool,
    pub required_activities: Vec<RequiredActivityDto>,
}

impl PromotionCriteriaDto {
    /// C# `PromotionCriteriaDto.From`; `required_activity` is the joined `(id, name)` of `required_activity_id`.
    pub fn from_entity(x: &PromotionCriteriaEntity, required_activity: Option<(i32, String)>) -> Self {
        Self {
            id: x.id,
            technology: x.technology.as_str().to_owned(),
            seniority: x.seniority.as_str().to_owned(),
            sub_level: x.sub_level.as_str().to_owned(),
            work_experience_from_months: x.work_experience_from_months,
            work_experience_to_months: x.work_experience_to_months,
            required_experience: x.required_experience.clone(),
            english_level: x.english_level.as_str().to_owned(),
            required_activity_id: x.required_activity_id,
            required_activity_name: required_activity.as_ref().map(|(_, name)| name.clone()),
            ke_required: x.ke_required.as_str().to_owned(),
            activities_score: x.activities_score,
            is_active: x.is_active,
            required_activities: required_activity
                .map(|(id, name)| vec![RequiredActivityDto { id, name }])
                .unwrap_or_default(),
        }
    }
}
