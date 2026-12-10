//! HTTP plumbing shared by the app and the testkit: middleware stack, CORS, SPA serving, listening and graceful
//! shutdown.

mod cors;
pub mod spa;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Once;
use std::time::Duration;

use axum::Router;
use axum::extract::{DefaultBodyLimit, Request};
use axum::middleware::{from_fn, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use tokio_util::sync::CancellationToken;
use tower::Layer;
use tower_http::catch_panic::CatchPanicLayer;
use tower_http::compression::CompressionLayer;
use tower_http::normalize_path::{NormalizePath, NormalizePathLayer};
use tower_http::trace::TraceLayer;

pub use cors::{CorsOrigins, cors};

use crate::auth::{authenticate, require_authenticated};
use crate::state::AppState;

/// Kestrel's default request body limit.
pub const MAX_REQUEST_BODY_BYTES: usize = 30_000_000;

/// Installs the `ring` rustls provider once per process (reqwest/sqlx/lettre are built without a default).
pub fn install_crypto_provider() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // ring instead of aws-lc-rs: no C/CMake toolchain needed to build; the post-quantum key exchange that
        // deprecation points at is irrelevant for an internal API. Err only when a provider is already installed.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

/// Wraps a slice router: every route requires a signed-in caller (the C# fallback policy); the handler's policy
/// extractor then decides 403. Use in every slice crate's `router()`.
///
/// Call it once, on the crate's complete router (routes added afterwards are not covered).
pub fn authenticated(router: Router<AppState>) -> Router<AppState> {
    // axum panics on a route layer without routes; an unported crate has none yet.
    if router.has_routes() {
        router.route_layer(from_fn(require_authenticated))
    } else {
        router
    }
}

/// The complete application: slice routers + anonymous routes + SPA fallback + middleware, with trailing-slash
/// normalization outside routing. `web_root` is `{content root}/wwwroot`.
pub fn app(api: Router<AppState>, state: AppState, web_root: PathBuf) -> NormalizePath<Router> {
    let cors_origins = CorsOrigins::new(&state.settings.cors_origins);
    let router = api
        .fallback(move |request: Request| spa::fallback(web_root.clone(), request))
        .layer(from_fn_with_state(state.clone(), authenticate))
        .layer(from_fn_with_state(cors_origins, cors))
        .layer(DefaultBodyLimit::max(MAX_REQUEST_BODY_BYTES))
        .layer(CompressionLayer::new())
        .layer(CatchPanicLayer::custom(|_| {
            tracing::error!("request handler panicked");
            axum::http::StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }))
        .layer(TraceLayer::new_for_http())
        .with_state(state);
    NormalizePathLayer::trim_trailing_slash().layer(router)
}

/// Where to listen, from `ASPNETCORE_URLS`/`DOTNET_URLS`/config `urls` (`;`-separated, `http://` only — TLS
/// ends at Nginx), else `ASPNETCORE_HTTP_PORTS`/`DOTNET_HTTP_PORTS`, else Kestrel's `http://localhost:5000`.
pub fn listen_addresses(urls: Option<&str>, http_ports: Option<&str>) -> Vec<SocketAddr> {
    let mut out = Vec::new();
    if let Some(urls) = urls.filter(|u| !u.trim().is_empty()) {
        for url in urls.split(';').map(str::trim).filter(|u| !u.is_empty()) {
            let Some(rest) = url.strip_prefix("http://").or_else(|| url.strip_prefix("HTTP://")) else {
                tracing::warn!(
                    url,
                    "only http:// URLs are served (TLS terminates at the reverse proxy); skipped"
                );
                continue;
            };
            let authority = rest.split('/').next().unwrap_or_default();
            let (host, port) = match authority.rsplit_once(':') {
                Some((host, port)) if !port.contains(']') => (host, port.parse().unwrap_or(80)),
                _ => (authority, 80),
            };
            out.extend(addresses_for(host, port));
        }
        return out;
    }
    if let Some(ports) = http_ports.filter(|p| !p.trim().is_empty()) {
        for port in ports.split(';').filter_map(|p| p.trim().parse::<u16>().ok()) {
            out.push(SocketAddr::from(([0, 0, 0, 0], port)));
        }
        return out;
    }
    addresses_for("localhost", 5000)
}

fn addresses_for(host: &str, port: u16) -> Vec<SocketAddr> {
    match host {
        "+" | "*" | "0.0.0.0" | "" => vec![SocketAddr::from(([0, 0, 0, 0], port))],
        "[::]" => vec![SocketAddr::from(([0u16; 8], port))],
        h if h.eq_ignore_ascii_case("localhost") => vec![SocketAddr::from(([127, 0, 0, 1], port))],
        h => match h.trim_start_matches('[').trim_end_matches(']').parse() {
            Ok(ip) => vec![SocketAddr::new(ip, port)],
            Err(_) => {
                // Kestrel binds any other host name to all interfaces.
                vec![SocketAddr::from(([0, 0, 0, 0], port))]
            }
        },
    }
}

/// Serves `app` on every address until `shutdown` is cancelled, then drains in-flight requests (up to 30 s).
pub async fn serve(
    app: NormalizePath<Router>,
    addresses: &[SocketAddr],
    shutdown: CancellationToken,
) -> std::io::Result<()> {
    let mut servers = tokio::task::JoinSet::new();
    for address in addresses {
        let listener = tokio::net::TcpListener::bind(address).await?;
        tracing::info!("Now listening on: http://{}", listener.local_addr()?);
        let service = axum::ServiceExt::<Request>::into_make_service(app.clone());
        let token = shutdown.clone();
        servers.spawn(async move {
            axum::serve(listener, service)
                .with_graceful_shutdown(token.cancelled_owned())
                .await
        });
    }
    shutdown.cancelled().await;
    let drained = tokio::time::timeout(Duration::from_secs(30), async {
        while let Some(result) = servers.join_next().await {
            if let Ok(Err(e)) = result {
                tracing::error!(error = %e, "server stopped with an error");
            }
        }
    })
    .await;
    if drained.is_err() {
        tracing::warn!("in-flight requests did not finish within 30 s; stopping anyway");
    }
    Ok(())
}

/// Cancels the token on Ctrl+C or SIGTERM (systemd stop).
pub fn cancel_on_signal(token: CancellationToken) {
    tokio::spawn(async move {
        let ctrl_c = async {
            let _ = tokio::signal::ctrl_c().await;
        };
        #[cfg(unix)]
        let terminate = async {
            match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
                Ok(mut s) => {
                    s.recv().await;
                }
                Err(_) => std::future::pending::<()>().await,
            }
        };
        #[cfg(not(unix))]
        let terminate = std::future::pending::<()>();
        tokio::select! {
            () = ctrl_c => {}
            () = terminate => {}
        }
        tracing::info!("Application is shutting down...");
        token.cancel();
    });
}

/// Placeholder for a C# action that is not ported yet: applies the action's policies (401/403 exactly like the
/// real endpoint) and answers an empty 500. Replace every use when the action is ported.
pub async fn not_ported<P: crate::auth::PolicySet>(_: crate::auth::Authorized<P>) -> crate::AppError {
    crate::AppError::internal("endpoint not ported yet")
}

/// Turns any error into ASP.NET's empty 500 (for `Result`-returning anonymous handlers).
pub fn internal_error(error: impl std::fmt::Display) -> Response {
    crate::AppError::internal(error).into_response()
}
