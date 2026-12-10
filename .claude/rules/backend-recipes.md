---
paths:
  - "LeoHR.Server/{Features,Shared}/**/*.cs"
  - "LeoHR.Server/Program.cs"
---

# Backend: how we usually solve it

Two ways to do something in the code? Use the one below. If it isn't listed, copy the newest feature (Onboarding).

## Before designing a feature

1. Which domain owns the data: a new slice, or a new method on an existing service?
2. What comes from the Employee API? Read it through `IEmployeeLookup`; never copy it as truth.
3. What must be snapshotted or versioned so a past decision stays explainable?
4. What can be derived on read instead of stored?
5. Which policy guards it? An admin-only action adds the admin policy on the action.
6. Calendar day or moment? Bounded or growing list? (`backend.md` rules 9 and 10)
7. HR-editable defaults → a raw-SQL seed migration. Emails → an HR-editable template.

## Recipes

| Need | Do | Copy from |
|---|---|---|
| New use case | Method on the feature's service + one thin action | `Features/OnboardingTypes/` |
| Not found, broken rule, duplicate | `Result.Fail(new NotFoundError(…) / BusinessRuleError(msg, field) / DuplicateResourceError(…))` | `OnboardingTypesService.cs` |
| Read another slice | Query `LeoHrDbContext` with `.AsNoTracking()` | `OnboardingTypesService.ToDto` |
| Write another slice | `Shared/<Concern>/I<Name>` on a dedicated service in the owning slice | `IPromotionActivities.cs`, `IOnboardingTypeArchive.cs` |
| Derived number or status | Compute in the projection on every read; don't store | `OnboardingTypesService.ToDto`, `OnboardingFlowStatus` |
| Value a past decision depends on | Snapshot column set at creation | `PromotionEntity.LevelStartDate`, `OnboardingFlowEntity.ProbationMonths` |
| Flip a flag without moving "last edited" | `ExecuteUpdateAsync` (skips the audit stamp) + a one-line why comment | `OnboardingTypesService.SetArchived` |
| Feature-private helpers | `Internal/` folder in the slice (rules, mappers, messages, queries) | `Features/Promotions/Internal/` |
| Periodic work | `BackgroundService` + `PeriodicTimer`: at startup, then daily; new DI scope per run; catch and log; mark as sent before emailing | `MissingPromotionsJob.cs`, `PromotionReadyEmailJob.cs` |
| Email | `IEmailService` + a template in `email_templates`; values HTML-encoded; whitelist outside Production | `Shared/Email/`, `Features/Notifications/` |
| Seed HR-editable data | Raw SQL in `Up()` with `ON CONFLICT DO NOTHING`; `Down()` deletes | `Migrations/LeoHr/20261112112639_AddPromotionReadyEmail.cs` |
| Unique-constraint race | Named index + `catch (DbUpdateException ex) when (ex.IsUniqueViolation(index))` → `DuplicateResourceError` | `PromotionsService.cs`, `Shared/Data/DbUpdateExceptionExtensions.cs` |
| Feature toggle | `FeatureManagement` config + `[FeatureGate]` / `IFeatureManager`; the SPA reads the anonymous `GET /api/features` | `KnowledgeEvaluationsController.cs`, `Shared/FeatureFlags/` |
| Validation | `DataAnnotations` on request records; length constants on the entity (`OnboardingTypeEntity.NameMaxLength`) | `OnboardingTypesDto.cs` |
| Rows plus people's names | Query ids from the DB, then one batch `IEmployeeLookup.GetNamesByIdsAsync`; a missing name is empty, not an error | `KnowledgeEvaluationsService.ToDtos` |
| Stable ordering | Primary sort + `.ThenBy(x => x.Id)` | `OnboardingTaskQueries.cs` |
| Per-record access (assignee vs admin) | Small static helper in the slice | `OnboardingFlows/TaskAccess.cs` |

Known gap: a `DataAnnotations` failure returns ASP.NET's `ValidationProblemDetails`, not the
`{ errors: [{ errorMessage, propertyName, errorCode }] }` body that `.ToActionResult()` produces. The SPA reads only
the latter, so the user sees the fallback text instead of the validation message.
