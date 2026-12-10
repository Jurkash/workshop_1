//! ASP.NET-compatible configuration: the same files, keys and precedence as the C# server.
//!
//! Sources, lowest to highest precedence — exactly what `WebApplication.CreateBuilder` plus the C#
//! `Program.cs` produce:
//!
//! 1. `appsettings.json`
//! 2. `appsettings.{Environment}.json`
//! 3. environment variables, `Section__Key` form (`__` becomes `:`), e.g. `ConnectionStrings__LeoHr`
//! 4. `secrets.{Environment}.json` — added *after* the environment variables in C# `Program.cs`, so a value in the
//!    secrets file wins over an environment variable with the same key (kept as is for parity).
//!
//! Files are read from the content root: `ASPNETCORE_CONTENTROOT` if set, otherwise the working directory (the C#
//! default). Keys are case-insensitive. JSON arrays become `Key:0`, `Key:1`, … like .NET.
//! The environment name comes from `ASPNETCORE_ENVIRONMENT`, then `DOTNET_ENVIRONMENT`, default `Production`.

mod settings;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub use settings::{
    EmailCredentials, EmailSettings, EmployeeApiAuthSettings, EmployeeApiSettings, IdentityServerSettings,
    PromotionsSettings, Settings, SmtpSettings,
};

/// A configuration problem found at startup (missing required key, bad JSON file, unparsable value).
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// A configuration file exists but could not be read or parsed.
    #[error("configuration file {path}: {message}")]
    File {
        /// The file that failed.
        path: PathBuf,
        /// What went wrong.
        message: String,
    },
    /// A required key is missing or empty.
    #[error("configuration key '{0}' is required")]
    Missing(String),
    /// A key holds a value that cannot be converted to the expected type.
    #[error("configuration key '{key}' has an invalid value '{value}': expected {expected}")]
    Invalid {
        /// The key.
        key: String,
        /// The raw value.
        value: String,
        /// The expected type, e.g. `a boolean`.
        expected: &'static str,
    },
}

/// Flat, case-insensitive key/value view of every configuration source (the .NET `IConfiguration` model).
#[derive(Debug, Clone, Default)]
pub struct Configuration {
    /// Lower-cased `a:b:c` key → value.
    values: BTreeMap<String, String>,
}

/// The environment name the process runs in (`ASPNETCORE_ENVIRONMENT`, default `Production`).
pub fn environment_name() -> String {
    std::env::var("ASPNETCORE_ENVIRONMENT")
        .ok()
        .or_else(|| std::env::var("DOTNET_ENVIRONMENT").ok())
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "Production".to_owned())
}

/// The content root the configuration files and `wwwroot/` are read from.
pub fn content_root() -> PathBuf {
    std::env::var("ASPNETCORE_CONTENTROOT")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."))
}

impl Configuration {
    /// Loads every source in C# precedence order (see the module docs).
    pub fn load(
        content_root: &Path,
        environment: &str,
        env_vars: impl IntoIterator<Item = (String, String)>,
    ) -> Result<Self, ConfigError> {
        let mut config = Self::default();
        config.add_json_file(&content_root.join("appsettings.json"))?;
        config.add_json_file(&content_root.join(format!("appsettings.{environment}.json")))?;
        config.add_env_vars(env_vars);
        config.add_json_file(&content_root.join(format!("secrets.{environment}.json")))?;
        Ok(config)
    }

    /// Adds an optional JSON file; a missing file is skipped, an invalid one is an error.
    pub fn add_json_file(&mut self, path: &Path) -> Result<(), ConfigError> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => {
                return Err(ConfigError::File {
                    path: path.to_owned(),
                    message: e.to_string(),
                });
            }
        };
        // .NET tolerates a UTF-8 BOM in appsettings files.
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        let value: serde_json::Value = serde_json::from_str(text).map_err(|e| ConfigError::File {
            path: path.to_owned(),
            message: e.to_string(),
        })?;
        self.add_json_value("", &value);
        Ok(())
    }

    /// Adds environment variables, mapping `Section__Key` to `Section:Key`.
    pub fn add_env_vars(&mut self, vars: impl IntoIterator<Item = (String, String)>) {
        for (key, value) in vars {
            self.set(&key.replace("__", ":"), value);
        }
    }

    /// Sets one value, overriding any lower-precedence source.
    pub fn set(&mut self, key: &str, value: impl Into<String>) {
        self.values.insert(key.to_lowercase(), value.into());
    }

    fn add_json_value(&mut self, prefix: &str, value: &serde_json::Value) {
        let child = |name: &str| {
            if prefix.is_empty() {
                name.to_owned()
            } else {
                format!("{prefix}:{name}")
            }
        };
        match value {
            serde_json::Value::Object(map) => map.iter().for_each(|(k, v)| self.add_json_value(&child(k), v)),
            serde_json::Value::Array(items) => {
                items
                    .iter()
                    .enumerate()
                    .for_each(|(i, v)| self.add_json_value(&child(&i.to_string()), v));
            }
            serde_json::Value::Null => self.set(prefix, ""),
            serde_json::Value::String(s) => self.set(prefix, s.clone()),
            other => self.set(prefix, other.to_string()),
        }
    }

    /// The value at `key` (case-insensitive), if any.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(&key.to_lowercase()).map(String::as_str)
    }

    /// The value at `key` unless missing or blank.
    pub fn get_non_empty(&self, key: &str) -> Option<&str> {
        self.get(key).filter(|v| !v.trim().is_empty())
    }

    /// A required, non-blank string (a C# `[Required] string` option).
    pub fn required(&self, key: &str) -> Result<String, ConfigError> {
        self.get_non_empty(key)
            .map(str::to_owned)
            .ok_or_else(|| ConfigError::Missing(key.to_owned()))
    }

    /// A boolean parsed like .NET `bool.Parse` (case-insensitive `true`/`false`); `None` when missing or empty.
    pub fn get_bool(&self, key: &str) -> Result<Option<bool>, ConfigError> {
        match self.get_non_empty(key).map(str::trim) {
            None => Ok(None),
            Some(v) if v.eq_ignore_ascii_case("true") => Ok(Some(true)),
            Some(v) if v.eq_ignore_ascii_case("false") => Ok(Some(false)),
            Some(v) => Err(ConfigError::Invalid {
                key: key.to_owned(),
                value: v.to_owned(),
                expected: "a boolean",
            }),
        }
    }

    /// An integer; `None` when missing or empty.
    pub fn get_i64(&self, key: &str) -> Result<Option<i64>, ConfigError> {
        match self.get_non_empty(key).map(str::trim) {
            None => Ok(None),
            Some(v) => v.parse().map(Some).map_err(|_| ConfigError::Invalid {
                key: key.to_owned(),
                value: v.to_owned(),
                expected: "an integer",
            }),
        }
    }

    /// The values of an array section (`Key:0`, `Key:1`, …) in index order, like binding to `string[]`.
    pub fn get_list(&self, key: &str) -> Vec<String> {
        let prefix = format!("{}:", key.to_lowercase());
        let mut items: Vec<(u64, &String)> = self
            .values
            .range(prefix.clone()..)
            .take_while(|(k, _)| k.starts_with(&prefix))
            .filter_map(|(k, v)| {
                let rest = &k[prefix.len()..];
                (!rest.contains(':'))
                    .then(|| rest.parse::<u64>().ok().map(|i| (i, v)))
                    .flatten()
            })
            .collect();
        items.sort_by_key(|(i, _)| *i);
        items.into_iter().map(|(_, v)| v.clone()).collect()
    }

    /// Whether any key exists under `section` (how the .NET binder decides a nested object is non-null).
    pub fn has_section(&self, section: &str) -> bool {
        let prefix = format!("{}:", section.to_lowercase());
        self.values
            .range(prefix.clone()..)
            .next()
            .is_some_and(|(k, _)| k.starts_with(&prefix))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn later_sources_override_earlier_ones_case_insensitively() {
        let mut config = Configuration::default();
        config.add_json_value(
            "",
            &serde_json::json!({"Cors": {"AllowedOrigins": ["a", "b"]}, "X": {"Y": true}}),
        );
        config.add_env_vars([("cors__allowedorigins__0".to_owned(), "c".to_owned())]);
        assert_eq!(config.get_list("Cors:AllowedOrigins"), vec!["c", "b"]);
        assert_eq!(config.get_bool("x:y").unwrap(), Some(true));
        assert!(config.has_section("cors"));
    }
}
