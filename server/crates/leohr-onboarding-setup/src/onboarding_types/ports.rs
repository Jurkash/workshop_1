//! [`OnboardingTypeArchiveService`] — C# `Features/OnboardingTypes/OnboardingTypeArchiveService.cs`.

use async_trait::async_trait;
use leohr_core::AppResult;
use leohr_core::onboarding::AffectedTypeDto;
use leohr_core::ports::OnboardingTypeArchive;
use sqlx::PgConnection;

/// Finds and archives the active types a template change would leave without an enabled active template.
#[derive(Debug, Clone, Copy, Default)]
pub struct OnboardingTypeArchiveService;

#[async_trait]
impl OnboardingTypeArchive for OnboardingTypeArchiveService {
    async fn types_left_empty_by(&self, db: &mut PgConnection, template_id: i32) -> AppResult<Vec<AffectedTypeDto>> {
        let types = sqlx::query_as!(
            AffectedTypeDto,
            "SELECT t.id, t.name FROM onboarding_types t
              WHERE NOT t.is_archived
                AND EXISTS (SELECT 1 FROM onboarding_type_templates x
                              JOIN onboarding_task_templates tt ON tt.id = x.template_id
                             WHERE x.type_id = t.id AND x.template_id = $1 AND x.is_enabled AND tt.is_active)
                AND NOT EXISTS (SELECT 1 FROM onboarding_type_templates x
                                  JOIN onboarding_task_templates tt ON tt.id = x.template_id
                                 WHERE x.type_id = t.id AND x.template_id <> $1 AND x.is_enabled AND tt.is_active)
              ORDER BY t.name",
            template_id
        )
        .fetch_all(db)
        .await?;
        Ok(types)
    }

    // A direct update skips the audit stamp, like archive and restore: this must not move "last edited" either.
    async fn archive_types_left_empty_by(&self, db: &mut PgConnection, template_id: i32) -> AppResult<()> {
        sqlx::query!(
            "UPDATE onboarding_types t SET is_archived = true
              WHERE NOT t.is_archived
                AND EXISTS (SELECT 1 FROM onboarding_type_templates x
                              JOIN onboarding_task_templates tt ON tt.id = x.template_id
                             WHERE x.type_id = t.id AND x.template_id = $1 AND x.is_enabled AND tt.is_active)
                AND NOT EXISTS (SELECT 1 FROM onboarding_type_templates x
                                  JOIN onboarding_task_templates tt ON tt.id = x.template_id
                                 WHERE x.type_id = t.id AND x.template_id <> $1 AND x.is_enabled AND tt.is_active)",
            template_id
        )
        .execute(db)
        .await?;
        Ok(())
    }
}
