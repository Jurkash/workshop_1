//! [`OnboardingCandidatesService`] — C# `Features/OnboardingSettings/OnboardingCandidatesService.cs`.

use async_trait::async_trait;
use leohr_core::AppResult;
use leohr_core::employees::{ApiEmployee, EmployeeLookup};
use leohr_core::onboarding::{
    EmployeeCandidateDto, ResponsibleCandidateDto, active_with_position, candidates_for_role, find_role,
    matches_position, to_candidates,
};
use leohr_core::ports::OnboardingCandidates;
use sqlx::PgConnection;

/// Who may own a flow, take a role's task or fill a person field.
#[derive(Debug, Clone, Copy, Default)]
pub struct OnboardingCandidatesService;

#[async_trait]
impl OnboardingCandidates for OnboardingCandidatesService {
    async fn responsible_candidates(
        &self,
        db: &mut PgConnection,
        lookup: &EmployeeLookup,
    ) -> AppResult<Vec<ResponsibleCandidateDto>> {
        let employees = lookup.all().await?;
        let allowed = sqlx::query_scalar!("SELECT position FROM responsible_positions")
            .fetch_all(db)
            .await?;
        let mut candidates: Vec<ResponsibleCandidateDto> = active_with_position(&employees, &allowed)
            .into_iter()
            .map(|e| ResponsibleCandidateDto {
                id: e.id.clone(),
                full_name: format!("{} {}", e.first_name, e.last_name).trim().to_owned(),
                position: e.position.as_deref().map(|p| p.trim().to_owned()),
            })
            .collect();
        candidates.sort_by_key(|c| c.full_name.to_lowercase());
        Ok(candidates)
    }

    async fn assignee_candidates(
        &self,
        _: &mut PgConnection,
        lookup: &EmployeeLookup,
        role_key: Option<&str>,
    ) -> AppResult<Vec<EmployeeCandidateDto>> {
        let employees = lookup.all().await?;
        let active: Vec<&ApiEmployee> = employees.iter().filter(|e| e.active).collect();
        // Only a task without a responsible role may go to anyone; a role task goes to that role's holders only.
        let Some(role_key) = role_key else {
            return Ok(to_candidates(active));
        };
        Ok(find_role(Some(role_key))
            .map(|role| candidates_for_role(role, active))
            .unwrap_or_default())
    }

    async fn person_field_candidates(
        &self,
        _: &mut PgConnection,
        lookup: &EmployeeLookup,
        restriction_key: Option<&str>,
    ) -> AppResult<Vec<EmployeeCandidateDto>> {
        let employees = lookup.all().await?;
        let active = employees.iter().filter(|e| e.active);
        Ok(match restriction_key.filter(|k| !k.trim().is_empty()) {
            None => to_candidates(active),
            Some(key) => to_candidates(active.filter(|e| matches_position(e, key))),
        })
    }
}
