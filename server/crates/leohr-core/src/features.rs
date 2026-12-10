//! Feature flags from the `FeatureManagement` section (C# `Microsoft.FeatureManagement` + `FeatureFlagNames`).
//!
//! A flag is on when its value is `true` (case-insensitive) or an object whose `EnabledFor` lists the
//! `AlwaysOn` filter; missing means off. Use [`FeatureFlags::gate`] where C# has `[FeatureGate]`.

use crate::config::{ConfigError, Configuration};
use crate::error::AppError;

/// The flags LeoHR knows (C# `FeatureFlagNames`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feature {
    /// Knowledge evaluations (off in Production).
    KnowledgeEvaluation,
    /// Cache the Employee API employee list (and per-user history).
    EmployeeDataCache,
}

impl Feature {
    /// The configuration name, `FeatureManagement:<name>`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::KnowledgeEvaluation => "KnowledgeEvaluation",
            Self::EmployeeDataCache => "EmployeeDataCache",
        }
    }
}

/// The evaluated flags. Configuration is not reloaded at runtime, so they are read once at startup.
#[derive(Debug, Clone, Copy, Default)]
pub struct FeatureFlags {
    /// `FeatureManagement:KnowledgeEvaluation`.
    pub knowledge_evaluation: bool,
    /// `FeatureManagement:EmployeeDataCache`.
    pub employee_data_cache: bool,
}

impl FeatureFlags {
    /// Reads every known flag.
    pub fn from_configuration(config: &Configuration) -> Result<Self, ConfigError> {
        Ok(Self {
            knowledge_evaluation: read(config, Feature::KnowledgeEvaluation)?,
            employee_data_cache: read(config, Feature::EmployeeDataCache)?,
        })
    }

    /// Whether `feature` is on.
    pub const fn is_enabled(&self, feature: Feature) -> bool {
        match feature {
            Feature::KnowledgeEvaluation => self.knowledge_evaluation,
            Feature::EmployeeDataCache => self.employee_data_cache,
        }
    }

    /// `[FeatureGate]`: a disabled feature answers 404 (`application/problem+json`, like the C# server).
    /// Call it after the policy check, as ASP.NET authorizes before running action filters.
    pub fn gate(&self, feature: Feature) -> Result<(), AppError> {
        if self.is_enabled(feature) {
            Ok(())
        } else {
            Err(AppError::NotFoundProblem)
        }
    }
}

fn read(config: &Configuration, feature: Feature) -> Result<bool, ConfigError> {
    let key = format!("FeatureManagement:{}", feature.name());
    if let Some(value) = config.get_bool(&key)? {
        return Ok(value);
    }
    let always_on = (0..16)
        .map_while(|i| config.get(&format!("{key}:EnabledFor:{i}:Name")))
        .any(|name| name.eq_ignore_ascii_case("AlwaysOn"));
    Ok(always_on)
}
