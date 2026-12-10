//! Test support for LeoHR integration tests — the Rust counterpart of `LeoHR.Server.IntegrationTests/Infrastructure`.
//!
//! [`TestApp`] runs the real router in-process (no socket) against a real PostgreSQL:
//! `LEOHR_TEST_CONNECTION_STRING` when set (CI), otherwise a reusable `postgres:16` container
//! (`leohr-testkit-postgres`, started once and kept between runs). Like the C# suite, the database is never reset:
//! use unique names ([`unique`]). The Employee API is a [`FakeEmployeeApi`], email is recorded by a
//! [`RecordingEmailTransport`], and callers are described by the `X-Test-User` header ([`TestUser`]).
//!
//! ```ignore
//! #[tokio::test]
//! async fn hr_lists_types() {
//!     let app = TestApp::start(leohr_onboarding_setup::router()).await;
//!     let response = app.get("/api/onboarding/types").user(&TestUser::onboarding_writer("u1")).send().await;
//!     assert_eq!(response.status(), 200);
//! }
//! ```
//!
//! Test authentication exists only here: the production binary has no way to enable it.
#![forbid(unsafe_code)]

mod app;
mod auth;
mod database;
mod email;
mod employees;

pub use app::{ALLOWED_CORS_ORIGIN, TestApp, TestAppBuilder, TestRequest, TestResponse, test_settings};
pub use auth::{Access, HeaderAuthenticator, TEST_USER_HEADER, TestUser};
pub use database::{connection_options, test_pool};
pub use email::{RecordingEmailTransport, SentEmail};
pub use employees::FakeEmployeeApi;

/// A unique lower-case hex token (at least 8 characters) for ids and names; the database is never reset.
pub fn unique_token() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{:08x}{n:x}", (nanos ^ u128::from(std::process::id()) << 32) as u64)
}

/// `"{prefix} {unique token}"` — a name that won't collide with other tests or earlier runs.
pub fn unique(prefix: &str) -> String {
    format!("{prefix} {}", unique_token())
}
