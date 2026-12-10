//! The test database: `LEOHR_TEST_CONNECTION_STRING` (CI's Postgres service; Npgsql or URL form) or a reusable
//! `postgres:16` container started on first use. Migrations run once per test process.

use std::time::Duration;

use sqlx::PgPool;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use testcontainers::core::IntoContainerPort;
use testcontainers::{ImageExt, ReuseDirective, runners::AsyncRunner};
use testcontainers_modules::postgres::Postgres;
use tokio::sync::OnceCell;

const CONTAINER_NAME: &str = "leohr-testkit-postgres";

static OPTIONS: OnceCell<PgConnectOptions> = OnceCell::const_new();

/// Connection options of the migrated test database (starts the container on first call).
pub async fn connection_options() -> PgConnectOptions {
    OPTIONS
        .get_or_init(|| async {
            let options = match std::env::var("LEOHR_TEST_CONNECTION_STRING")
                .ok()
                .filter(|v| !v.trim().is_empty())
            {
                Some(text) => {
                    leohr_core::db::parse_connection_string(&text)
                        .expect("LEOHR_TEST_CONNECTION_STRING is not a valid connection string")
                        .0
                }
                None => start_container().await,
            };
            let pool = PgPoolOptions::new()
                .max_connections(1)
                .connect_with(options.clone())
                .await
                .expect(
                    "cannot connect to the test database (is Docker running, or LEOHR_TEST_CONNECTION_STRING set?)",
                );
            leohr_core::db::migrate(&pool)
                .await
                .expect("migrating the test database failed");
            pool.close().await;
            options
        })
        .await
        .clone()
}

/// A pool on the test database for one test (pools must not outlive the test's runtime).
pub async fn test_pool() -> PgPool {
    PgPoolOptions::new()
        .max_connections(5)
        .acquire_timeout(Duration::from_secs(30))
        .connect_lazy_with(connection_options().await)
}

// Reused across runs (never removed), so test runs don't pile up containers; `docker rm -f leohr-testkit-postgres`
// starts from an empty database.
async fn start_container() -> PgConnectOptions {
    let container = Postgres::default()
        .with_tag("16-alpine")
        .with_container_name(CONTAINER_NAME)
        .with_reuse(ReuseDirective::Always)
        .start()
        .await
        .expect("starting the postgres:16 test container failed (is Docker running?)");
    let host = container.get_host().await.expect("container host").to_string();
    let port = container.get_host_port_ipv4(5432.tcp()).await.expect("container port");
    PgConnectOptions::new_without_pgpass()
        .host(&host)
        .port(port)
        .username("postgres")
        .password("postgres")
        .database("postgres")
}
