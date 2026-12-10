//! Cross-cutting code of the LeoHR server — the Rust counterpart of the C# `Shared/` folder,
//! `Models/Entities/` and `Shared/Extensions`.
//!
//! Feature crates (`leohr-promotions`, `leohr-activities`, …) depend only on this crate, never on each other.
//! Everything that two slices share lives here: configuration, the database pool, the error/result type and its
//! HTTP mapping, authentication and policies, JSON conventions, paging, the Employee API client, email, feature
//! flags, entities and the cross-slice traits ([`ports`]).
//!
//! See `server/ARCHITECTURE.md` for the conventions every slice follows.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod audit;
pub mod auth;
pub mod config;
pub mod db;
pub mod email;
pub mod employees;
pub mod entities;
pub mod error;
pub mod extract;
pub mod features;
pub mod http;
pub mod jobs;
pub mod json;
pub mod onboarding;
pub mod paging;
pub mod ports;
pub mod promotions;
pub mod state;
pub mod time;
pub mod validation;

pub use error::{AppError, AppResult, NoContent};
pub use state::AppState;

/// Re-exports used by this crate's macros, so slice crates need no direct `sqlx`/`serde` dependency for them.
#[doc(hidden)]
pub mod __private {
    pub use serde;
    pub use sqlx;
}
