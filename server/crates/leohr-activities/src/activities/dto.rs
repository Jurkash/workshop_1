//! Request and response types of the catalogue (C# `ActivityDto.cs`).

use leohr_core::entities::{ActivityCategory, ActivityEntity, ActivityPeriod, Technology};
use leohr_core::validation::{Validate, Validator};
use serde::{Deserialize, Serialize};

/// A catalogue activity (C# `ActivityDto`); enums as their names.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityDto {
    pub id: i32,
    pub category: String,
    pub name: String,
    pub within_period: String,
    pub points: i32,
    pub is_active: bool,
    pub technology: Option<String>,
    pub is_promotion_requirement: bool,
}

impl ActivityDto {
    /// C# `ActivitiesService.MapToDto`.
    pub fn new(a: &ActivityEntity, is_promotion_requirement: bool) -> Self {
        Self {
            id: a.id,
            category: a.category.as_str().to_owned(),
            name: a.name.clone(),
            within_period: a.within_period.as_str().to_owned(),
            points: a.points,
            is_active: a.is_active,
            technology: a.technology.map(|t| t.as_str().to_owned()),
            is_promotion_requirement,
        }
    }
}

/// Active activities of one category (C# `CategorizedActivity`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CategorizedActivity {
    pub category: String,
    pub activities: Vec<ActivityDto>,
}

/// `POST /api/activities` (C# `CreateActivityRequest`).
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CreateActivityRequest {
    pub category: ActivityCategory,
    pub name: Option<String>,
    pub within_period: ActivityPeriod,
    pub points: i32,
    pub technology: Option<Technology>,
}

/// `PUT /api/activities/{id}` (C# `UpdateActivityRequest`, the same fields and rules).
pub type UpdateActivityRequest = CreateActivityRequest;

impl Validate for CreateActivityRequest {
    fn validate(&self, v: &mut Validator) {
        v.required_str("Name", self.name.as_deref());
        v.range("Points", Some(self.points), 0, 1000);
    }
}
