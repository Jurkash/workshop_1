//! [`TestApp`] — the in-process app (C# `LeoHrApiFactory` + `HttpClient`).

use std::path::PathBuf;
use std::sync::Arc;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, Request, StatusCode, header};
use http_body_util::BodyExt;
use leohr_core::AppState;
use leohr_core::config::{Configuration, Settings};
use leohr_core::ports::Ports;
use serde::Serialize;
use serde::de::DeserializeOwned;
use tower::ServiceExt;
use tower_http::normalize_path::NormalizePath;

use crate::{FakeEmployeeApi, HeaderAuthenticator, RecordingEmailTransport, TEST_USER_HEADER, TestUser};

/// The CORS origin the test configuration allows (C# `LeoHrApiFactory.AllowedCorsOrigin`).
pub const ALLOWED_CORS_ORIGIN: &str = "https://employee.example.test";

/// A running in-process app.
pub struct TestApp {
    /// The state handlers see (pool on the test database, fakes, settings).
    pub state: AppState,
    /// The fake Employee API (starts empty).
    pub employees: Arc<FakeEmployeeApi>,
    /// Every email "sent".
    pub email: Arc<RecordingEmailTransport>,
    service: NormalizePath<Router>,
}

/// Configures a [`TestApp`] before it starts.
#[derive(Default)]
pub struct TestAppBuilder {
    overrides: Vec<(String, String)>,
    ports: Option<Ports>,
    web_root: Option<PathBuf>,
}

impl TestAppBuilder {
    /// Overrides a configuration value (`"FeatureManagement:KnowledgeEvaluation", "false"`).
    pub fn config(mut self, key: &str, value: &str) -> Self {
        self.overrides.push((key.to_owned(), value.to_owned()));
        self
    }

    /// The cross-slice ports (default: [`Ports::unwired`]; full-app tests pass the app's real wiring).
    pub fn ports(mut self, ports: Ports) -> Self {
        self.ports = Some(ports);
        self
    }

    /// Serve the SPA from this directory (default: none, like the C# test build).
    pub fn web_root(mut self, path: impl Into<PathBuf>) -> Self {
        self.web_root = Some(path.into());
        self
    }

    /// Starts the app with `api` (a slice crate's `router()`, or the app's full API router) behind the production
    /// middleware stack.
    pub async fn start(self, api: Router<AppState>) -> TestApp {
        init_tracing();
        leohr_core::http::install_crypto_provider();
        let settings = test_settings(&self.overrides);
        let employees = Arc::new(FakeEmployeeApi::default());
        let email = Arc::new(RecordingEmailTransport::default());
        let state = AppState {
            db: crate::test_pool().await,
            features: settings.features,
            settings: Arc::new(settings),
            employee_api: employees.clone(),
            email: email.clone(),
            authenticator: Arc::new(HeaderAuthenticator),
            ports: self.ports.unwrap_or_else(Ports::unwired),
        };
        let web_root = self
            .web_root
            .unwrap_or_else(|| PathBuf::from("/nonexistent-leohr-wwwroot"));
        let service = leohr_core::http::app(api, state.clone(), web_root);
        TestApp {
            state,
            employees,
            email,
            service,
        }
    }
}

/// The settings a test app runs with: `server/appsettings.json` in the `IntegrationTest` environment (so neither
/// `appsettings.Test.json` nor a developer's secrets are loaded), plus the C# factory's overrides.
pub fn test_settings(overrides: &[(String, String)]) -> Settings {
    let content_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut config =
        Configuration::load(&content_root, "IntegrationTest", Vec::new()).expect("server/appsettings.json");
    for (key, value) in [
        ("ConnectionStrings:LeoHr", "Host=unused"),
        ("IdentityServer:Authority", "https://identity.invalid"),
        ("EmployeeApi:BaseUrl", "https://employee-api.invalid"),
        (
            "EmployeeApi:Auth:TokenEndpoint",
            "https://identity.invalid/connect/token",
        ),
        ("EmployeeApi:Auth:ClientId", "integration-tests"),
        ("EmployeeApi:Auth:ClientSecret", "integration-tests"),
        ("EmployeeApi:Auth:Scope", "employee"),
        ("Cors:AllowedOrigins:0", ALLOWED_CORS_ORIGIN),
    ] {
        config.set(key, value);
    }
    for (key, value) in overrides {
        config.set(key, value.as_str());
    }
    Settings::from_configuration(&config, "IntegrationTest").expect("test settings")
}

fn init_tracing() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "warn".into()))
        .with_test_writer()
        .try_init();
}

impl TestApp {
    /// A builder for non-default configuration.
    pub fn builder() -> TestAppBuilder {
        TestAppBuilder::default()
    }

    /// Starts with default configuration and unwired ports.
    pub async fn start(api: Router<AppState>) -> Self {
        TestAppBuilder::default().start(api).await
    }

    /// The test database pool.
    pub fn db(&self) -> &sqlx::PgPool {
        &self.state.db
    }

    /// A request with any method.
    pub fn request(&self, method: Method, uri: &str) -> TestRequest<'_> {
        TestRequest {
            app: self,
            method,
            uri: uri.to_owned(),
            headers: HeaderMap::new(),
            body: Bytes::new(),
        }
    }

    /// `GET uri`.
    pub fn get(&self, uri: &str) -> TestRequest<'_> {
        self.request(Method::GET, uri)
    }

    /// `POST uri`.
    pub fn post(&self, uri: &str) -> TestRequest<'_> {
        self.request(Method::POST, uri)
    }

    /// `PUT uri`.
    pub fn put(&self, uri: &str) -> TestRequest<'_> {
        self.request(Method::PUT, uri)
    }

    /// `PATCH uri`.
    pub fn patch(&self, uri: &str) -> TestRequest<'_> {
        self.request(Method::PATCH, uri)
    }

    /// `DELETE uri`.
    pub fn delete(&self, uri: &str) -> TestRequest<'_> {
        self.request(Method::DELETE, uri)
    }
}

/// A request being built; [`TestRequest::send`] runs it through the app.
pub struct TestRequest<'a> {
    app: &'a TestApp,
    method: Method,
    uri: String,
    headers: HeaderMap,
    body: Bytes,
}

impl TestRequest<'_> {
    /// Adds a header.
    pub fn header(mut self, name: &str, value: &str) -> Self {
        let name = HeaderName::from_bytes(name.as_bytes()).expect("header name");
        self.headers
            .append(name, HeaderValue::from_str(value).expect("header value"));
        self
    }

    /// Signs in as `user` (`X-Test-User`).
    pub fn user(self, user: &TestUser) -> Self {
        let value = user.to_header();
        self.header(TEST_USER_HEADER, &value)
    }

    /// A JSON body (`application/json; charset=utf-8`).
    pub fn json(mut self, body: &impl Serialize) -> Self {
        self.body = serde_json::to_vec(body).expect("serializable body").into();
        self.header(header::CONTENT_TYPE.as_str(), "application/json; charset=utf-8")
    }

    /// A raw body with an explicit content type (for malformed-input tests).
    pub fn raw_body(mut self, content_type: &str, body: &str) -> Self {
        self.body = Bytes::copy_from_slice(body.as_bytes());
        self.header(header::CONTENT_TYPE.as_str(), content_type)
    }

    /// Runs the request.
    pub async fn send(self) -> TestResponse {
        let mut request = Request::builder().method(self.method).uri(&self.uri);
        if let Some(headers) = request.headers_mut() {
            *headers = self.headers;
        }
        let request = request.body(Body::from(self.body)).expect("valid request");
        let response = self
            .app
            .service
            .clone()
            .oneshot(request)
            .await
            .expect("infallible service");
        let (parts, body) = response.into_parts();
        let body = body.collect().await.expect("readable body").to_bytes();
        TestResponse {
            status: parts.status,
            headers: parts.headers,
            body,
        }
    }
}

/// A finished response.
#[derive(Debug, Clone)]
pub struct TestResponse {
    /// Status code.
    pub status: StatusCode,
    /// Headers.
    pub headers: HeaderMap,
    /// Body bytes.
    pub body: Bytes,
}

impl TestResponse {
    /// The status as a number (compare with `200`).
    pub fn status(&self) -> u16 {
        self.status.as_u16()
    }

    /// A header value as text.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|v| v.to_str().ok())
    }

    /// The body as UTF-8 text.
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    /// The body parsed as JSON.
    pub fn json<T: DeserializeOwned>(&self) -> T {
        serde_json::from_slice(&self.body)
            .unwrap_or_else(|e| panic!("body is not the expected JSON ({e}): {}", self.text()))
    }

    /// The body as a JSON value.
    pub fn json_value(&self) -> serde_json::Value {
        self.json()
    }
}
