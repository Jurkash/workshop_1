//! Typed settings bound from [`Configuration`], with the C# defaults and the `ValidateOnStart` checks.

use super::{ConfigError, Configuration};
use crate::features::FeatureFlags;

/// Everything the server reads from configuration, bound once at startup.
#[derive(Debug, Clone)]
pub struct Settings {
    /// `ASPNETCORE_ENVIRONMENT` (`Production`, `Test`, `Development`, …).
    pub environment: String,
    /// `ConnectionStrings:LeoHr` — Npgsql key/value form or a `postgres://` URL.
    pub connection_string: String,
    /// `IdentityServer` section (JWT validation).
    pub identity: IdentityServerSettings,
    /// `Email` section.
    pub email: EmailSettings,
    /// `EmployeeApi` section.
    pub employee_api: EmployeeApiSettings,
    /// `Cors:AllowedOrigins`.
    pub cors_origins: Vec<String>,
    /// `Promotions` section.
    pub promotions: PromotionsSettings,
    /// `FeatureManagement` section.
    pub features: FeatureFlags,
}

/// `IdentityServer` section (C# `AddAuthenticationArgs`; `Authority` and `ApiName` are validated on start).
#[derive(Debug, Clone)]
pub struct IdentityServerSettings {
    /// OIDC authority, e.g. `https://identity.leobit.co`; also the expected token issuer.
    pub authority: String,
    /// Expected audience (`ApiName`, `LeoHR`).
    pub api_name: String,
    /// When true the discovery document and JWKS must be fetched over HTTPS.
    pub require_https_metadata: bool,
}

/// `Email` section (C# `EmailSettings`).
#[derive(Debug, Clone)]
pub struct EmailSettings {
    /// Default sender address.
    pub from: String,
    /// Domains the relay may send as; any other sender falls back to [`EmailSettings::from`].
    pub sender_domains: Vec<String>,
    /// SMTP relay.
    pub smtp: SmtpSettings,
    /// SMTP login, when configured.
    pub credentials: Option<EmailCredentials>,
    /// Only `email_whitelist` addresses receive mail. On unless an environment opts out (Production).
    pub whitelist_enabled: bool,
    /// Base URL of the SPA, used for links in emails.
    pub app_base_url: String,
}

impl EmailSettings {
    /// The SPA link to one promotion (`{AppBaseUrl}/promotions/{id}`).
    pub fn promotion_url(&self, promotion_id: i32) -> String {
        format!("{}/promotions/{promotion_id}", self.app_base_url.trim_end_matches('/'))
    }
}

/// `Email:SmtpSettings`.
#[derive(Debug, Clone)]
pub struct SmtpSettings {
    /// Relay host.
    pub host: String,
    /// Relay port.
    pub port: u16,
    /// STARTTLS (System.Net.Mail `EnableSsl`), default true.
    pub enable_ssl: bool,
}

/// `Email:Credentials`.
#[derive(Clone)]
pub struct EmailCredentials {
    /// SMTP user name.
    pub username: String,
    /// SMTP password.
    pub password: String,
}

/// `EmployeeApi` section. Not validated at startup: like C#, a bad value fails on the first call.
#[derive(Debug, Clone)]
pub struct EmployeeApiSettings {
    /// API base URL.
    pub base_url: String,
    /// Per-request timeout (default 30 s).
    pub timeout_seconds: u64,
    /// Lifetime of the cached employee list (default 60 min, at least 1).
    pub cache_expiration_minutes: u64,
    /// OAuth2 client-credentials settings.
    pub auth: EmployeeApiAuthSettings,
}

/// `EmployeeApi:Auth`.
#[derive(Clone)]
pub struct EmployeeApiAuthSettings {
    /// Token endpoint, e.g. `https://identity.leobit.co/connect/token`.
    pub token_endpoint: String,
    /// Client id.
    pub client_id: String,
    /// Client secret (`secrets.{Env}.json`).
    pub client_secret: String,
    /// Requested scope (default `employee`).
    pub scope: String,
}

/// `Promotions` section.
#[derive(Debug, Clone)]
pub struct PromotionsSettings {
    /// A leaver cleanup above this many removes nothing (default 10).
    pub max_leavers_per_cleanup: i32,
}

impl Settings {
    /// Binds and validates every section.
    pub fn from_configuration(config: &Configuration, environment: &str) -> Result<Self, ConfigError> {
        let connection_string = config
            .get_non_empty("ConnectionStrings:LeoHr")
            .ok_or_else(|| ConfigError::Missing("ConnectionStrings:LeoHr".to_owned()))?
            .to_owned();
        Ok(Self {
            environment: environment.to_owned(),
            connection_string,
            identity: IdentityServerSettings {
                authority: config.required("IdentityServer:Authority")?,
                api_name: config.required("IdentityServer:ApiName")?,
                require_https_metadata: config.get_bool("IdentityServer:RequireHttpsMetadata")?.unwrap_or(false),
            },
            email: email_settings(config)?,
            employee_api: employee_api_settings(config)?,
            cors_origins: config.get_list("Cors:AllowedOrigins"),
            promotions: PromotionsSettings {
                max_leavers_per_cleanup: int(config, "Promotions:MaxLeaversPerCleanup", 10)?,
            },
            features: FeatureFlags::from_configuration(config)?,
        })
    }

    /// Whether this is the Production environment (case-insensitive, like `IsProduction()`).
    pub fn is_production(&self) -> bool {
        self.environment.eq_ignore_ascii_case("Production")
    }
}

fn email_settings(config: &Configuration) -> Result<EmailSettings, ConfigError> {
    let credentials = config.has_section("Email:Credentials").then(|| EmailCredentials {
        username: config.get("Email:Credentials:Username").unwrap_or_default().to_owned(),
        password: config.get("Email:Credentials:Password").unwrap_or_default().to_owned(),
    });
    let port = int(config, "Email:SmtpSettings:Port", 0)?;
    Ok(EmailSettings {
        from: config.required("Email:From")?,
        sender_domains: config.get_list("Email:SenderDomains"),
        smtp: SmtpSettings {
            host: config.get("Email:SmtpSettings:Host").unwrap_or_default().to_owned(),
            port: u16::try_from(port).unwrap_or(0),
            enable_ssl: config.get_bool("Email:SmtpSettings:EnableSsl")?.unwrap_or(true),
        },
        credentials,
        whitelist_enabled: config.get_bool("Email:WhitelistEnabled")?.unwrap_or(true),
        app_base_url: config.required("Email:AppBaseUrl")?,
    })
}

fn employee_api_settings(config: &Configuration) -> Result<EmployeeApiSettings, ConfigError> {
    let text = |key: &str| config.get(key).unwrap_or_default().to_owned();
    Ok(EmployeeApiSettings {
        base_url: text("EmployeeApi:BaseUrl"),
        timeout_seconds: u64::try_from(int(config, "EmployeeApi:TimeoutSeconds", 30)?).unwrap_or(30),
        cache_expiration_minutes: u64::try_from(int(config, "EmployeeApi:CacheExpirationMinutes", 60)?)
            .unwrap_or(1)
            .max(1),
        auth: EmployeeApiAuthSettings {
            token_endpoint: text("EmployeeApi:Auth:TokenEndpoint"),
            client_id: text("EmployeeApi:Auth:ClientId"),
            client_secret: text("EmployeeApi:Auth:ClientSecret"),
            scope: config.get("EmployeeApi:Auth:Scope").unwrap_or("employee").to_owned(),
        },
    })
}

fn int(config: &Configuration, key: &str, default: i32) -> Result<i32, ConfigError> {
    match config.get_i64(key)? {
        None => Ok(default),
        Some(v) => i32::try_from(v).map_err(|_| ConfigError::Invalid {
            key: key.to_owned(),
            value: v.to_string(),
            expected: "a 32-bit integer",
        }),
    }
}

// Hand-written so the secrets never reach a log or panic message through `{:?}`.
impl std::fmt::Debug for EmailCredentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EmailCredentials")
            .field("username", &self.username)
            .field("password", &"<redacted>")
            .finish()
    }
}

impl std::fmt::Debug for EmployeeApiAuthSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EmployeeApiAuthSettings")
            .field("token_endpoint", &self.token_endpoint)
            .field("client_id", &self.client_id)
            .field("client_secret", &"<redacted>")
            .field("scope", &self.scope)
            .finish()
    }
}
