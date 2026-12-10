//! This crate's implementations of the cross-slice ports (`leohr_core::ports`), wired into `AppState` by the app.
//! Both live in the `employee_activities` slice, which owns the `employee_activities` table.

pub use crate::employee_activities::ports::{ActivityVersionsService, PromotionActivitiesService};
