//! The production Employee API client (C# `EmployeeApiClient` + Duende client-credentials token management).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use chrono::NaiveDate;
use serde::Deserialize;

use super::{ApiDateTime, ApiEmployee, EmployeeApiClient, EmployeeApiError, EmployeeHistorySnapshot};
use crate::config::EmployeeApiSettings;

const STALE_RETENTION: Duration = Duration::from_secs(12 * 60 * 60);
/// Tokens are renewed this long before they expire (Duende's default cache buffer).
const TOKEN_BUFFER: Duration = Duration::from_secs(60);

struct Cached<T> {
    value: T,
    stored_at: Instant,
}

/// Calls `GET /employee` and `GET /employeehistory/user/{id}` with an OAuth2 client-credentials token.
pub struct HttpEmployeeApiClient {
    settings: EmployeeApiSettings,
    cache_enabled: bool,
    http: reqwest::Client,
    token: tokio::sync::Mutex<Option<Cached<(String, Duration)>>>,
    // Serializes cache fills, like the C# SemaphoreSlim: concurrent cold requests make one fetch.
    cache_lock: tokio::sync::Mutex<()>,
    all: RwLock<Option<Cached<Arc<[ApiEmployee]>>>>,
    history: Mutex<HashMap<String, Cached<Vec<EmployeeHistorySnapshot>>>>,
}

impl HttpEmployeeApiClient {
    /// Builds the client. `cache_enabled` is the `EmployeeDataCache` feature flag.
    pub fn new(settings: EmployeeApiSettings, cache_enabled: bool) -> Result<Self, EmployeeApiError> {
        crate::http::install_crypto_provider();
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(settings.timeout_seconds))
            .gzip(true)
            .brotli(true)
            .build()
            .map_err(|e| EmployeeApiError(e.to_string()))?;
        Ok(Self {
            settings,
            cache_enabled,
            http,
            token: tokio::sync::Mutex::new(None),
            cache_lock: tokio::sync::Mutex::new(()),
            all: RwLock::new(None),
            history: Mutex::new(HashMap::new()),
        })
    }

    fn ttl(&self) -> Duration {
        Duration::from_secs(self.settings.cache_expiration_minutes.max(1) * 60)
    }

    async fn access_token(&self, force_new: bool) -> Result<String, EmployeeApiError> {
        let mut token = self.token.lock().await;
        if !force_new
            && let Some(t) = token.as_ref()
            && t.stored_at.elapsed() + TOKEN_BUFFER < t.value.1
        {
            return Ok(t.value.0.clone());
        }
        #[derive(Deserialize)]
        struct TokenResponse {
            access_token: String,
            expires_in: Option<u64>,
        }
        let auth = &self.settings.auth;
        let response = self
            .http
            .post(&auth.token_endpoint)
            .form(&[
                ("grant_type", "client_credentials"),
                ("client_id", auth.client_id.as_str()),
                ("client_secret", auth.client_secret.as_str()),
                ("scope", auth.scope.as_str()),
            ])
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|e| EmployeeApiError(format!("token request failed: {e}")))?;
        let body: TokenResponse = response
            .json()
            .await
            .map_err(|e| EmployeeApiError(format!("token response: {e}")))?;
        let lifetime = Duration::from_secs(body.expires_in.unwrap_or(300));
        *token = Some(Cached {
            value: (body.access_token.clone(), lifetime),
            stored_at: Instant::now(),
        });
        Ok(body.access_token)
    }

    /// GET with the bearer token; one retry with a fresh token on 401.
    async fn get_bytes(&self, path: &str) -> Result<Vec<u8>, EmployeeApiError> {
        let url = format!("{}{path}", self.settings.base_url.trim_end_matches('/'));
        let mut force_new = false;
        loop {
            let token = self.access_token(force_new).await?;
            let response = self
                .http
                .get(&url)
                .bearer_auth(token)
                .header(reqwest::header::ACCEPT, "application/json")
                .send()
                .await
                .map_err(|e| EmployeeApiError(format!("GET {path}: {e}")))?;
            if response.status() == reqwest::StatusCode::UNAUTHORIZED && !force_new {
                force_new = true;
                continue;
            }
            let response = response
                .error_for_status()
                .map_err(|e| EmployeeApiError(format!("GET {path}: {e}")))?;
            return response
                .bytes()
                .await
                .map(|b| b.to_vec())
                .map_err(|e| EmployeeApiError(format!("GET {path}: {e}")));
        }
    }

    async fn fetch_all(&self) -> Result<Arc<[ApiEmployee]>, EmployeeApiError> {
        let bytes = self.get_bytes("/employee").await?;
        let raw: Option<Vec<EmployeeJson>> =
            crate::json::de::from_slice(&bytes).map_err(|e| EmployeeApiError(format!("GET /employee: {e}")))?;
        let employees = raw
            .unwrap_or_default()
            .into_iter()
            .filter(|e| e.id.as_deref().is_some_and(|id| !id.is_empty()))
            .map(EmployeeJson::into_employee)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(employees.into())
    }

    fn store(&self, employees: Arc<[ApiEmployee]>) -> Arc<[ApiEmployee]> {
        tracing::info!(count = employees.len(), "Cached employees from the Employee API");
        if let Ok(mut all) = self.all.write() {
            *all = Some(Cached {
                value: employees.clone(),
                stored_at: Instant::now(),
            });
        }
        employees
    }

    fn cached(&self, max_age: Duration) -> Option<Arc<[ApiEmployee]>> {
        let all = self.all.read().ok()?;
        all.as_ref()
            .filter(|c| c.stored_at.elapsed() < max_age)
            .map(|c| c.value.clone())
    }
}

#[async_trait]
impl EmployeeApiClient for HttpEmployeeApiClient {
    async fn get_all(&self) -> Result<Arc<[ApiEmployee]>, EmployeeApiError> {
        if !self.cache_enabled {
            return self.fetch_all().await;
        }
        if let Some(fresh) = self.cached(self.ttl()) {
            return Ok(fresh);
        }
        let _guard = self.cache_lock.lock().await;
        if let Some(fresh) = self.cached(self.ttl()) {
            return Ok(fresh);
        }
        match self.fetch_all().await {
            Ok(employees) => Ok(self.store(employees)),
            Err(e) => match self.cached(STALE_RETENTION) {
                // Serve the last good list rather than failing every consumer at once on a transient blip.
                Some(stale) => {
                    tracing::warn!(error = %e, count = stale.len(), "Employee API fetch failed; serving stale employees");
                    Ok(stale)
                }
                None => {
                    tracing::error!(error = %e, "Employee API fetch failed and no cached data is available");
                    Err(e)
                }
            },
        }
    }

    async fn refresh_all(&self) -> Result<(), EmployeeApiError> {
        let _guard = self.cache_lock.lock().await;
        let employees = self.fetch_all().await?;
        self.store(employees);
        Ok(())
    }

    async fn get_history(&self, user_id: &str) -> Vec<EmployeeHistorySnapshot> {
        if self.cache_enabled
            && let Ok(history) = self.history.lock()
            && let Some(hit) = history.get(user_id).filter(|c| c.stored_at.elapsed() < self.ttl())
        {
            return hit.value.clone();
        }
        let path = format!(
            "/employeehistory/user/{}",
            percent_encoding::utf8_percent_encode(user_id, URI_DATA)
        );
        let result = async {
            let bytes = self.get_bytes(&path).await?;
            let raw: Option<Vec<HistoryJson>> =
                crate::json::de::from_slice(&bytes).map_err(|e| EmployeeApiError(e.to_string()))?;
            let mut snapshots = raw
                .unwrap_or_default()
                .into_iter()
                .map(HistoryJson::into_snapshot)
                .collect::<Result<Vec<_>, _>>()?;
            snapshots.sort_by_key(|a| a.timestamp);
            Ok::<_, EmployeeApiError>(snapshots)
        }
        .await;
        match result {
            Ok(snapshots) => {
                if self.cache_enabled
                    && let Ok(mut history) = self.history.lock()
                {
                    let ttl = self.ttl();
                    history.retain(|_, c| c.stored_at.elapsed() < ttl);
                    history.insert(
                        user_id.to_owned(),
                        Cached {
                            value: snapshots.clone(),
                            stored_at: Instant::now(),
                        },
                    );
                }
                snapshots
            }
            Err(e) => {
                // History is display-only: degrade to empty (also covers a 404) and retry on the next call.
                tracing::warn!(error = %e, user_id, "Employee API history fetch failed; treating as no history");
                Vec::new()
            }
        }
    }
}

/// .NET `Uri.EscapeDataString` (everything but RFC 3986 unreserved characters), except that `.` is encoded too, so
/// an id of `..` can't turn into a parent-path segment of the Employee API URL.
const URI_DATA: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'~');

fn date_only(field: &str, value: Option<&str>) -> Result<Option<NaiveDate>, EmployeeApiError> {
    value
        .map(|text| {
            ApiDateTime::parse(text)
                .map(|d| d.date())
                .ok_or_else(|| EmployeeApiError(format!("{field}: '{text}' is not a date")))
        })
        .transpose()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EmployeeJson {
    id: Option<String>,
    full_name: Option<String>,
    email: Option<String>,
    #[serde(default)]
    active: bool,
    employment: Option<String>,
    profile: Option<String>,
    seniority: Option<String>,
    seniority_sublevel: Option<String>,
    location: Option<String>,
    position: Option<String>,
    manager: Option<String>,
    manager_id: Option<String>,
    hr_manager: Option<String>,
    hr_manager_id: Option<String>,
    mentor: Option<String>,
    english_level: Option<String>,
    birthday: Option<String>,
    start_date: Option<String>,
    career_start: Option<String>,
    ke_info: Option<String>,
    level: Option<i32>,
    projects: Option<Vec<String>>,
}

impl EmployeeJson {
    fn into_employee(self) -> Result<ApiEmployee, EmployeeApiError> {
        let id = self.id.unwrap_or_default();
        let full_name = self.full_name.unwrap_or_default();
        let (first_name, last_name) = match full_name.split_once(' ') {
            Some((first, last)) => (first.to_owned(), last.to_owned()),
            None => (full_name.clone(), String::new()),
        };
        let email = match self.email {
            Some(email) if !email.trim().is_empty() => email,
            _ => format!("{}@leobit.com", id.to_lowercase()),
        };
        Ok(ApiEmployee {
            birthday: date_only("birthday", self.birthday.as_deref())?,
            start_date: date_only("startDate", self.start_date.as_deref())?,
            career_start: date_only("careerStart", self.career_start.as_deref())?,
            id,
            full_name,
            first_name,
            last_name,
            email,
            active: self.active,
            employment: self.employment.unwrap_or_default(),
            profile: self.profile,
            seniority: self.seniority,
            seniority_sub_level: self.seniority_sublevel,
            location: self.location,
            position: self.position,
            manager: self.manager,
            manager_id: self.manager_id,
            hr_manager: self.hr_manager,
            hr_manager_id: self.hr_manager_id,
            mentor: self.mentor,
            english_level: self.english_level,
            ke_info: self.ke_info,
            level: self.level,
            projects: self.projects.unwrap_or_default(),
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HistoryJson {
    timestamp: Option<String>,
    #[serde(default)]
    active: bool,
    employment: Option<String>,
    location: Option<String>,
    termination_date: Option<String>,
    seniority: Option<String>,
    seniority_sub_level: Option<String>,
    profile: Option<String>,
    position: Option<String>,
    manager: Option<String>,
    hr_manager: Option<String>,
    mentor: Option<String>,
    english_level: Option<String>,
    level: Option<i32>,
    start_date: Option<String>,
    full_time_start_date: Option<String>,
}

impl HistoryJson {
    fn into_snapshot(self) -> Result<EmployeeHistorySnapshot, EmployeeApiError> {
        let timestamp = match self.timestamp.as_deref() {
            // C# default(DateTime).
            None => ApiDateTime {
                value: NaiveDate::from_ymd_opt(1, 1, 1)
                    .and_then(|d| d.and_hms_opt(0, 0, 0))
                    .unwrap_or_default(),
                kind: super::DateTimeKind::Unspecified,
            },
            Some(text) => ApiDateTime::parse(text).ok_or_else(|| EmployeeApiError(format!("timestamp: '{text}'")))?,
        };
        Ok(EmployeeHistorySnapshot {
            timestamp,
            active: self.active,
            termination_date: date_only("terminationDate", self.termination_date.as_deref())?,
            start_date: date_only("startDate", self.start_date.as_deref())?,
            full_time_start_date: date_only("fullTimeStartDate", self.full_time_start_date.as_deref())?,
            employment: self.employment,
            location: self.location,
            seniority: self.seniority,
            seniority_sub_level: self.seniority_sub_level,
            profile: self.profile,
            position: self.position,
            manager: self.manager,
            hr_manager: self.hr_manager,
            mentor: self.mentor,
            english_level: self.english_level,
            level: self.level,
        })
    }
}
