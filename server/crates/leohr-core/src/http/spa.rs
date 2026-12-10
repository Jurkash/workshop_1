//! The SPA and its static files from `wwwroot/` (C# `UseDefaultFiles` + `MapStaticAssets` +
//! `MapFallbackToFile("/index.html")`), all anonymous.
//!
//! * An existing file is served (`GET`/`HEAD`): fingerprinted Angular bundles (`main-ABCD1234.js`) with
//!   `Cache-Control: public, max-age=31536000, immutable`, everything else (`index.html`, `favicon.ico`) with
//!   `no-cache`.
//! * Any other path that looks like a file (last segment has a `.`) is "no endpoint": ASP.NET's fallback policy
//!   answers 401 to anonymous callers, 404 otherwise.
//! * An unknown `/api/...` path is 404 (C# served `index.html` there — fixed on purpose).
//! * Every other path is a client-side route: `index.html` (`no-cache`), or 404 without a build.

use std::path::PathBuf;

use axum::body::Body;
use axum::extract::Request;
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use tower::ServiceExt;
use tower_http::services::{ServeDir, ServeFile};

use crate::auth::auth_state;

const IMMUTABLE: &str = "public, max-age=31536000, immutable";
const NO_CACHE: &str = "no-cache";

/// The router fallback serving the SPA from `web_root` (`{content root}/wwwroot`).
pub async fn fallback(web_root: PathBuf, request: Request) -> Response {
    let path = request.uri().path().to_owned();
    let lower = path.to_ascii_lowercase();
    let is_api = lower == "/api" || lower.starts_with("/api/");
    let file_like = path.rsplit('/').next().is_some_and(|segment| segment.contains('.'));
    let policy_error = auth_state(request.extensions()).fallback_policy_error();
    let readable = matches!(*request.method(), Method::GET | Method::HEAD);
    let (parts, _) = request.into_parts();

    if !is_api && readable {
        let probe = Request::from_parts(parts.clone(), Body::empty());
        let served = ServeDir::new(&web_root)
            .append_index_html_on_directories(true)
            .oneshot(probe)
            .await;
        if let Ok(response) = served
            && response.status() != StatusCode::NOT_FOUND
        {
            let cache = if is_fingerprinted(&path) { IMMUTABLE } else { NO_CACHE };
            return with_cache(response.map(Body::new), cache);
        }
    }
    if file_like {
        return policy_error.map_or_else(|| StatusCode::NOT_FOUND.into_response(), IntoResponse::into_response);
    }
    if !is_api {
        // A client-side route; ASP.NET's fallback answered every method with the page.
        let mut index = Request::from_parts(parts, Body::empty());
        if !readable {
            *index.method_mut() = Method::GET;
        }
        if let Ok(response) = ServeFile::new(web_root.join("index.html")).oneshot(index).await
            && response.status() != StatusCode::NOT_FOUND
        {
            return with_cache(response.map(Body::new), NO_CACHE);
        }
    }
    StatusCode::NOT_FOUND.into_response()
}

fn with_cache(mut response: Response, value: &'static str) -> Response {
    if response.status().is_success() || response.status() == StatusCode::NOT_MODIFIED {
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static(value));
    }
    response
}

/// Angular's esbuild output names: `<name>-<8+ upper-case letters/digits>.<ext>`.
fn is_fingerprinted(path: &str) -> bool {
    let file = path.rsplit('/').next().unwrap_or_default();
    let Some((stem, _ext)) = file.rsplit_once('.') else {
        return false;
    };
    let Some((_, hash)) = stem.rsplit_once('-') else {
        return false;
    };
    hash.len() >= 8 && hash.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::is_fingerprinted;

    #[test]
    fn recognizes_angular_bundle_names() {
        assert!(is_fingerprinted("/main-7KXZ2LQH.js"));
        assert!(is_fingerprinted("/chunk-AB12CD34.js"));
        assert!(!is_fingerprinted("/index.html"));
        assert!(!is_fingerprinted("/assets/logo-small.svg"));
    }
}
