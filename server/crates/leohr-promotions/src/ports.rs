//! This crate's implementations of the cross-slice ports (`leohr_core::ports`), wired into `AppState` by the app.
//! Each lives in its owning slice and is re-exported here under the C# service name.

pub use crate::promotions::ports::{
    PromotionCriteriaHistoryService, PromotionCriteriaTicksService, PromotionKnowledgeEvaluationService,
};
