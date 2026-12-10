//! Request type of the `PromotionCriteria` slice (C# `Features/PromotionCriteria/PromotionCriteriaDto.cs`); the
//! response is the shared `leohr_core::promotions::PromotionCriteriaDto`.

use leohr_core::entities::{EnglishLevel, KeRequirement, Seniority, SubLevel, Technology};
use leohr_core::validation::{Validate, Validator};
use serde::Deserialize;

/// `POST /api/promotion-criteria` and `PUT /api/promotion-criteria/{id}` body.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PromotionCriteriaRequest {
    pub technology: Technology,
    pub seniority: Seniority,
    pub sub_level: SubLevel,
    pub work_experience_from_months: Option<i32>,
    pub work_experience_to_months: Option<i32>,
    pub required_experience: Option<String>,
    pub english_level: EnglishLevel,
    pub required_activity_id: Option<i32>,
    pub ke_required: KeRequirement,
    pub activities_score: Option<i32>,
}

impl Validate for PromotionCriteriaRequest {
    fn validate(&self, v: &mut Validator) {
        v.range("WorkExperienceFromMonths", self.work_experience_from_months, 0, 600);
        v.range("WorkExperienceToMonths", self.work_experience_to_months, 0, 600);
        v.max_length("RequiredExperience", self.required_experience.as_deref(), 300);
    }
}
