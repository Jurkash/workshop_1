//! C# `PromotionMessages` and `CriteriaLabels`: resource names, failure messages and the criteria tick keys.

pub const PROMOTION: &str = "Promotion";
pub const ACTIVITY: &str = "Activity";
pub const EMPLOYEE: &str = "Employee";

pub const NOT_YOUR_PROMOTION: &str = "You can only access your own promotions.";
pub const PROMOTION_NOT_IN_PROGRESS: &str =
    "Activities can only be added or removed while the promotion is in progress.";
pub const PROMOTION_NOT_READY_TO_SEND: &str = "Only promotions in the Ready to Send status can be sent.";
pub const CRITERIA_NOT_MET: &str = "Every criterion must be met before the promotion can be sent.";
pub const KE_PLANNED_BLOCKS_SEND: &str =
    "A knowledge evaluation is still planned. Mark it Successful or Unsuccessful before sending.";
pub const ACTIVITY_SCORE_AUTOMATIC: &str =
    "\"Activity score required\" is set from the approved activities and can't be changed by hand.";
pub const ACTIVITY_ALREADY_ADDED: &str = "This activity has already been added to the promotion.";
pub const SENT_PROMOTION_NOT_EDITABLE: &str = "A sent promotion can no longer be edited.";
pub const KE_SUCCESSFUL_LOCKED: &str =
    "\"KE required\" can't be unticked while the promotion has a successful knowledge evaluation.";
pub const SENT_PROMOTION_READ_ONLY: &str = "The criteria and activities of a sent promotion can't be changed.";
pub const EXTRA_CC_NOT_FOUND: &str =
    "One or more of the added CC recipients could not be found or has no email address.";
pub const HOLDER_IS_PROMOTED_EMPLOYEE: &str = "The promotion holder can't be the employee being promoted.";
pub const LEVEL_NOT_AVAILABLE: &str = "Choose a level above the current one.";
pub const NO_CRITERIA_FOR_LEVEL: &str = "No criteria are set up for this level. Add criteria first.";
pub const UNKNOWN_CRITERION: &str = "This criterion isn't part of the promotion's criteria.";
pub const LEVEL_ALREADY_REACHED: &str = "The employee has already been promoted to this level.";
pub const NO_PROMOTION_TRACK: &str = "The employee's specialization has no promotion track.";
pub const NOT_EMPLOYEES_TRACK: &str = "A promotion can only be created on the employee's own track.";
pub const CURRENT_LEVEL_UNKNOWN: &str =
    "The employee's current level isn't recognised, so no promotion level can be offered.";

/// C# `CriteriaLabels`; keep in sync with `buildCriteriaChecklist` in `promotion-criteria.util.ts`.
pub mod labels {
    pub const ENGLISH_LEVEL: &str = "English level";
    pub const ACTIVITY_SCORE: &str = "Activity score required";
    pub const WORK_EXPERIENCE: &str = "Work experience";
    pub const REQUIRED_EXPERIENCE: &str = "Required experience";
    pub const KE_REQUIRED: &str = "KE required";
    pub const REQUIRED_ACHIEVEMENT: &str = "Required achievement";
}
