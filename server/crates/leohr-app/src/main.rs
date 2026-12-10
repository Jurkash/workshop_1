//! `leohr-server` — the LeoHR API + SPA host (C# `Program.cs`).
//!
//! Startup order mirrors the C# host: configuration → settings validation → database migrations → background jobs →
//! listen. Configuration and environment contract are unchanged (see `server/ARCHITECTURE.md`, "Configuration").
#![forbid(unsafe_code)]

use std::sync::Arc;

use anyhow::Context;
use leohr_core::AppState;
use leohr_core::auth::jwt::JwtAuthenticator;
use leohr_core::config::{self, Configuration, Settings};
use leohr_core::email::SmtpEmailTransport;
use leohr_core::employees::HttpEmployeeApiClient;
use tokio_util::sync::CancellationToken;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    leohr_core::http::install_crypto_provider();
    let environment = config::environment_name();
    let content_root = config::content_root();
    let configuration = Configuration::load(&content_root, &environment, std::env::vars())
        .context("loading appsettings / secrets files")?;
    init_tracing(&configuration);
    let settings = Settings::from_configuration(&configuration, &environment).context("invalid configuration")?;
    tracing::info!(environment, content_root = %content_root.display(), "Starting LeoHR");

    let (connect_options, max_connections) = leohr_core::db::parse_connection_string(&settings.connection_string)?;
    let db = leohr_core::db::connect_lazy(connect_options, max_connections);
    leohr_core::db::migrate(&db)
        .await
        .context("applying database migrations")?;

    let employee_api =
        HttpEmployeeApiClient::new(settings.employee_api.clone(), settings.features.employee_data_cache)?;
    let email = SmtpEmailTransport::new(settings.email.clone(), db.clone()).context("Email:SmtpSettings")?;
    let authenticator = JwtAuthenticator::new(settings.identity.clone())?;
    let state = AppState {
        db,
        features: settings.features,
        settings: Arc::new(settings),
        employee_api: Arc::new(employee_api),
        email: Arc::new(email),
        authenticator: Arc::new(authenticator),
        ports: leohr_app::ports(),
    };

    let shutdown = CancellationToken::new();
    leohr_core::http::cancel_on_signal(shutdown.clone());
    let jobs: Vec<_> = leohr_app::jobs()
        .into_iter()
        .map(|job| leohr_core::jobs::spawn(job, state.clone(), shutdown.clone()))
        .collect();

    let urls = std::env::var("ASPNETCORE_URLS")
        .or_else(|_| std::env::var("DOTNET_URLS"))
        .ok()
        .or_else(|| configuration.get_non_empty("urls").map(str::to_owned));
    let http_ports = std::env::var("ASPNETCORE_HTTP_PORTS")
        .or_else(|_| std::env::var("DOTNET_HTTP_PORTS"))
        .ok();
    let addresses = leohr_core::http::listen_addresses(urls.as_deref(), http_ports.as_deref());
    anyhow::ensure!(
        !addresses.is_empty(),
        "no http:// address to listen on (ASPNETCORE_URLS)"
    );

    let app = leohr_core::http::app(leohr_app::api_router(), state, content_root.join("wwwroot"));
    leohr_core::http::serve(app, &addresses, shutdown).await?;
    for job in jobs {
        let _ = job.await;
    }
    Ok(())
}

/// `RUST_LOG` when set, otherwise `Logging:LogLevel:Default` / `Logging:LogLevel:Microsoft.AspNetCore` mapped to
/// tracing levels (the latter for the HTTP layer).
fn init_tracing(configuration: &Configuration) {
    let level =
        |key: &str, fallback: &str| match configuration.get(key).unwrap_or(fallback).to_ascii_lowercase().as_str() {
            "trace" => "trace",
            "debug" => "debug",
            "warning" => "warn",
            "error" | "critical" => "error",
            "none" => "off",
            _ => "info",
        };
    let default = level("Logging:LogLevel:Default", "Information");
    let http = level("Logging:LogLevel:Microsoft.AspNetCore", "Warning");
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| format!("{default},tower_http={http},hyper={http},sqlx=warn").into());
    tracing_subscriber::fmt().with_env_filter(filter).init();
}
