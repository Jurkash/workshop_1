//! C# `KnowledgeEvaluationMessages`.

pub const PROMOTION: &str = "Promotion";
pub const KNOWLEDGE_EVALUATION: &str = "Knowledge evaluation";
pub const EMPLOYEE: &str = "Employee";
pub const NOT_YOUR_PROMOTION: &str = "You can only access your own promotions.";
pub const PROMOTION_SENT: &str = "A knowledge evaluation can't be planned for a sent promotion.";
pub const NOT_REQUIRED_FOR_LEVEL: &str = "The promotion's level doesn't require a knowledge evaluation.";
pub const EVALUATION_DATE_IN_PAST: &str = "A planned knowledge evaluation can't be scheduled in the past.";
pub const ALREADY_MET: &str = "The knowledge evaluation is already marked as met for this promotion.";
pub const DATE_IN_PAST: &str = "The requested date can't be in the past.";
pub const ALREADY_PLANNED: &str = "A knowledge evaluation is already planned for this promotion.";
pub const ALREADY_SUCCESSFUL: &str = "The knowledge evaluation for this promotion is already successful.";
pub const REQUEST_LOCKED: &str = "The request can only be changed while the evaluation is planned and has no date yet.";
pub const RESULT_RECORDED: &str = "A knowledge evaluation with a recorded result can't be edited.";
pub const INVALID_LINK: &str = "The link must be a valid http or https address.";
