---
paths:
  - "LeoHR.Server/Features/Onboarding*/**/*"
  - "LeoHR.Server/Shared/Onboarding/**/*"
  - "LeoHR.Server/Models/Entities/LeoHr/Onboarding*.cs"
  - "leohr.client/src/app/onboarding/**/*"
---

# Onboarding

- **Flow warnings have one source.** Anything that says "this flow needs attention" uses
  `FlowWarnings.Build(flow, isCompleted, context)` with the context from `OnboardingFlowData.LoadWarningContext()`:
  the flows list and detail (`warnings` on `OnboardingFlowDto`), the Flows page banner and row icons (client side,
  from the same `warnings`), and the Settings count (`IOnboardingFlowWarnings.CountFlowsWithWarningsAsync`). Don't
  count or detect warnings with a separate query: the Settings count once did, skipped a warning kind, and disagreed
  with the banner (IPR-4047, IPR-4077).
- **Overdue and Due today use the browser's date.** The Tasks page sends `today=yyyy-MM-dd`;
  `OnboardingTaskFilterModel.Today` falls back to the server's UTC date only when it is missing. Keep the row pills
  (computed in the browser) and the server's counts on the same date.

Details: `README.md` → "Onboarding flow warnings".
