---
paths:
  - "LeoHR.Server/Features/Onboarding*/**/*"
  - "LeoHR.Server/Shared/Onboarding/**/*"
  - "LeoHR.Server/Models/Entities/LeoHr/Onboarding*.cs"
  - "leohr.client/src/app/onboarding/**/*"
---

# Onboarding

How types, templates, flows and tasks work: `README.md` → "Onboarding". What must keep holding:

- **Statuses and counts are derived, never stored:** flow status (`Created`, `CreatedUnresolved`, `Completed`),
  task status (`NotStarted`, `InProgress`, `Done`), and a type's template and flow counts are computed on every read.
- **A running flow doesn't change when its sources change.** `ProbationMonths` is copied from settings when the flow
  is created, and task generation (`FlowTaskGeneration.cs`) copies the template's title, description, phase,
  milestone, due rule and fields onto each task.
- **Task due date** = anchor (`StartDate` or end of probation) ± the template's offset; Saturday moves to Friday,
  Sunday to Monday.
- **Task assignee** = the flow's responsible person if they hold the template's role, otherwise the role's default
  person from settings, otherwise unassigned (the flow shows as `CreatedUnresolved`).
- **Roles are a fixed code list** (`Shared/Onboarding/OnboardingRoles.cs`), matched to a person by exact job title
  from the Employee API.
- **Access:** controllers use `OnboardingWrite`; an admin-only action adds `OnboardingAdmin`
  (`OnboardingFlowsController.ChangeResponsible`). Assignee-versus-admin checks per task live in `TaskAccess.cs`.
- **Flow warnings have one source.** Anything that says "this flow needs attention" uses
  `FlowWarnings.Build(flow, isCompleted, context)` with the context from `OnboardingFlowData.LoadWarningContext()`:
  the flows list and detail (`warnings` on `OnboardingFlowDto`), the Flows page banner and row icons (client side,
  from the same `warnings`), and the Settings count (`IOnboardingFlowWarnings.CountFlowsWithWarningsAsync`). Don't
  count or detect warnings with a separate query: the Settings count once did, skipped a warning kind, and disagreed
  with the banner (IPR-4047, IPR-4077).
- **Overdue and Due today use the browser's date.** The Tasks page sends `today=yyyy-MM-dd`;
  `OnboardingTaskFilterModel.Today` falls back to the server's UTC date only when it is missing. Keep the row pills
  (computed in the browser) and the server's counts on the same date.
