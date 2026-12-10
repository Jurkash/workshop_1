//! CORS exactly as ASP.NET's default policy `WithOrigins(Cors:AllowedOrigins).AllowAnyHeader().AllowAnyMethod()`
//! answers it (tower-http's `CorsLayer` differs: 200 preflights, always-on `Vary`).
//!
//! * Preflight (`OPTIONS` + `Origin` + `Access-Control-Request-Method`): 204; for an allowed origin it echoes the
//!   origin, the requested method and the requested headers. Answered before authentication.
//! * Other requests from an allowed origin get `Access-Control-Allow-Origin`; other origins get nothing.

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

/// The configured origins (`Cors:AllowedOrigins`), normalized like ASP.NET (lower-case, no trailing slash).
#[derive(Debug, Clone, Default)]
pub struct CorsOrigins(Arc<[String]>);

impl CorsOrigins {
    /// Normalizes the configured origins.
    pub fn new(origins: &[String]) -> Self {
        Self(
            origins
                .iter()
                .map(|o| o.trim().trim_end_matches('/').to_ascii_lowercase())
                .collect(),
        )
    }

    fn allows(&self, origin: &str) -> bool {
        self.0.iter().any(|o| o == origin)
    }
}

fn header_str<'a>(headers: &'a HeaderMap, name: &header::HeaderName) -> Option<&'a str> {
    headers.get(name).and_then(|v| v.to_str().ok())
}

/// The CORS middleware (`axum::middleware::from_fn_with_state(CorsOrigins, cors)`).
pub async fn cors(State(origins): State<CorsOrigins>, request: Request, next: Next) -> Response {
    let Some(origin) = header_str(request.headers(), &header::ORIGIN).map(str::to_owned) else {
        return next.run(request).await;
    };
    let allowed = origins.allows(&origin);
    let origin_value = HeaderValue::from_str(&origin).ok();
    let is_preflight =
        request.method() == Method::OPTIONS && request.headers().contains_key(header::ACCESS_CONTROL_REQUEST_METHOD);
    if is_preflight {
        let mut response = StatusCode::NO_CONTENT.into_response();
        if allowed && let Some(origin_value) = origin_value {
            let headers = response.headers_mut();
            headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin_value);
            for (requested, allow) in [
                (
                    header::ACCESS_CONTROL_REQUEST_HEADERS,
                    header::ACCESS_CONTROL_ALLOW_HEADERS,
                ),
                (
                    header::ACCESS_CONTROL_REQUEST_METHOD,
                    header::ACCESS_CONTROL_ALLOW_METHODS,
                ),
            ] {
                if let Some(value) = request.headers().get(&requested).filter(|v| !v.is_empty()) {
                    headers.insert(allow, value.clone());
                }
            }
            if origins.0.len() > 1 {
                headers.insert(header::VARY, HeaderValue::from_static("Origin"));
            }
        }
        return response;
    }
    let mut response = next.run(request).await;
    if allowed && let Some(origin_value) = origin_value {
        response
            .headers_mut()
            .insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin_value);
        if origins.0.len() > 1 {
            response
                .headers_mut()
                .append(header::VARY, HeaderValue::from_static("Origin"));
        }
    }
    response
}
