//! Use cases of the `Promotions` slice (C# `PromotionsService`), one function per C# method, grouped by concern.

mod activities;
mod jobs;
mod read;
mod send;
mod write;

pub use activities::{add_activities, add_activity, approve_activity, remove_activity, revert_activity_approval};
pub use jobs::{create_missing_promotions, delete_leavers_promotions, notify_ready_promotions};
pub use read::{
    PromotionFilter, get_active_detail_for_employee, get_all, get_by_company_id, get_current_user_level, get_detail,
    get_detail_for_current_user, get_pending_approvals, get_target_levels,
};
pub use send::{get_email_recipients, send_promotion_email};
pub use write::{create, set_criterion, update, verify_criteria};
