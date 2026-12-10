---
paths:
  - "LeoHR.Server/Features/{Promotions,EmployeeActivities,Activities,PromotionCriteria,KnowledgeEvaluations}/**/*"
  - "LeoHR.Server/Shared/{Promotions,EmployeeActivities,PromotionCriteria}/**/*"
  - "LeoHR.Server/Models/Entities/LeoHr/{Promotion,EmployeeActivity,Activity}*.cs"
  - "leohr.client/src/app/{promotions,activities,promotion-criteria}/**/*"
---

# Promotions and activities

Read `README.md` → "Domain model" before changing promotion or activity logic. What must keep holding:

- **Snapshot or version, never recompute.** Anything a past decision depended on is frozen: `PointsSnapshot` at
  approval, `LevelStartDate` at promotion creation (never moved afterwards), and "Preserve history" edits of
  activities and criteria create a new version, so sent promotions keep the rules they were judged by.
- **Promotion status** is `InProgress ⇄ Ready → Sent`. `Ready` is never set by hand: `PromotionRules.SyncStatus`
  flips it when every required criterion is met. `Sent` is final.
- **One open promotion per active employee.** `MissingPromotionsJob` creates missing ones and soft-deletes leavers';
  sending a promotion creates the next one.
- **Sending** (`PromotionsService.SendPromotionEmail`) is the one irreversible step and is built to survive double
  clicks and partial failures: row lock, live re-check, email sent once, bookkeeping in the same transaction. Read
  `README.md` → "Sending a promotion" before touching it.
- **Knowledge evaluations** are behind the `KnowledgeEvaluation` feature flag, which is off in Production. A
  `Planned` evaluation blocks sending.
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
