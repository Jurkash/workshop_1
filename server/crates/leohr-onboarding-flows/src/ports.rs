//! This crate's implementations of the cross-slice ports (`leohr_core::ports`), wired into `AppState` by the app.
//! Each implementation lives in its owning slice and is re-exported here.

pub use crate::onboarding_flows::ports::OnboardingFlowWarningsService;
