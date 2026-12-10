---
paths:
  - "LeoHR.Server/Features/{Promotions,EmployeeActivities,Activities,PromotionCriteria,KnowledgeEvaluations}/**/*"
  - "LeoHR.Server/Shared/{Promotions,EmployeeActivities,PromotionCriteria}/**/*"
  - "LeoHR.Server/Models/Entities/LeoHr/{Promotion,EmployeeActivity,Activity}*.cs"
  - "leohr.client/src/app/{promotions,activities,promotion-criteria}/**/*"
---

# Promotions and activities

Read `README.md` → "Domain model" before changing promotion or activity logic: statuses, automatic promotions, the
activity window and what is snapshotted are described there.

- **`CarriedFromPromotionId` marks two different kinds of row**, and the code comments describe only the first:
  - a **carry-over clone** (`AddCarryOverAsync`): surplus points copied onto the next promotion, `Approved` from the
    start, an accounting artefact the employee doesn't own;
  - an **adopted pending activity** (`AdoptOrphanedAsync`): the employee's own `SelfReported` activity, moved from a
    finished promotion onto the new one.
- So to target clones only, check the status as well as the flag: a clone is never `Planned` or `SelfReported`. Don't
  block a write on the flag alone, and clear the flag if a change turns an adopted activity back into an editable one.
- Existing checks on the flag alone (`EmployeeActivitiesService.GetAll`, `EmployeeActivityData.FindUserActivity`,
  `RevertApprovalAsync`) treat adopted activities as clones. Don't copy that pattern into new code without the
  status check.
- A broken rule that only sounds like a duplicate (`OverallActiveSubmittedOnce`, `AlreadyCompletedInLevel`) is a
  `BusinessRuleError` (400), not a 409.

Details: `README.md` → "Carry-over clones".
