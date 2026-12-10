//! Warnings of running flows, computed on every read (C# `FlowWarnings`).

use std::collections::HashMap;

use leohr_core::employees::ApiEmployee;
use leohr_core::onboarding::matches_position;

use super::flow_data::FlowRow;
use crate::onboarding_flows::dto::{FlowWarningDto, FlowWarningKind};

/// What the warnings are computed from (C# `FlowWarningContext`); empty when the directory is unavailable.
#[derive(Debug, Clone, Default)]
pub(crate) struct FlowWarningContext {
    pub employees: HashMap<String, ApiEmployee>,
    pub allowed_positions: Vec<String>,
    pub inactive_default_role_names: Vec<String>,
}

/// The warnings of one flow; none for a completed flow or without a directory.
pub(crate) fn build(flow: &FlowRow, is_completed: bool, context: &FlowWarningContext) -> Vec<FlowWarningDto> {
    if is_completed || context.employees.is_empty() {
        return Vec::new();
    }
    let mut warnings = Vec::new();
    match context.employees.get(&flow.responsible_person_id).filter(|p| p.active) {
        None => warnings.push(warning(FlowWarningKind::ResponsibleInactive, Vec::new())),
        Some(person) if !context.allowed_positions.iter().any(|p| matches_position(person, p)) => {
            let moved = flow.responsible_position.as_deref().is_some_and(|recorded| {
                person
                    .position
                    .as_deref()
                    .is_none_or(|current| !eq_ignore_case(recorded.trim(), current.trim()))
            });
            let kind = if moved {
                FlowWarningKind::ResponsiblePositionChanged
            } else {
                FlowWarningKind::ResponsiblePositionNotAllowed
            };
            warnings.push(warning(kind, Vec::new()));
        }
        Some(_) => {}
    }
    if !context.inactive_default_role_names.is_empty() {
        warnings.push(warning(
            FlowWarningKind::RoleDefaultInactive,
            context.inactive_default_role_names.clone(),
        ));
    }
    warnings
}

fn warning(kind: FlowWarningKind, role_names: Vec<String>) -> FlowWarningDto {
    FlowWarningDto { kind, role_names }
}

/// C# `string.Equals(a, b, StringComparison.OrdinalIgnoreCase)`.
pub(crate) fn eq_ignore_case(a: &str, b: &str) -> bool {
    a.to_uppercase() == b.to_uppercase()
}
