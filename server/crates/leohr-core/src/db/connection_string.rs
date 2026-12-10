//! Npgsql connection strings (`Host=…;Port=…;Database=…;Username=…;Password=…`) → sqlx options, so the
//! `ConnectionStrings:LeoHr` value of the C# deployment works unchanged. `postgres://` URLs are accepted too.

use sqlx::postgres::{PgConnectOptions, PgSslMode};

/// A connection string that cannot be used.
#[derive(Debug, thiserror::Error)]
#[error("invalid ConnectionStrings:LeoHr: {0}")]
pub struct ConnectionStringError(String);

/// Parses an Npgsql key/value connection string or a `postgres://` URL. Also returns
/// `Maximum Pool Size` (Npgsql default 100).
pub fn parse_connection_string(text: &str) -> Result<(PgConnectOptions, u32), ConnectionStringError> {
    let text = text.trim();
    if text.starts_with("postgres://") || text.starts_with("postgresql://") {
        let options = text
            .parse()
            .map_err(|e: sqlx::Error| ConnectionStringError(e.to_string()))?;
        return Ok((options, 100));
    }
    let mut options = PgConnectOptions::new_without_pgpass().application_name("LeoHR");
    let mut max_pool = 100;
    for (index, part) in text.split(';').map(str::trim).filter(|p| !p.is_empty()).enumerate() {
        // The part itself is not echoed: it may be a piece of the password.
        let (key, value) = part
            .split_once('=')
            .ok_or_else(|| ConnectionStringError(format!("part {} has no '='", index + 1)))?;
        let (key, value) = (key.trim().to_ascii_lowercase().replace(' ', ""), value.trim());
        let number = || {
            value
                .parse::<u32>()
                .map_err(|_| ConnectionStringError(format!("'{part}' is not a number")))
        };
        options = match key.as_str() {
            "host" | "server" => options.host(value),
            "port" => options.port(u16::try_from(number()?).map_err(|_| ConnectionStringError(part.to_owned()))?),
            "database" | "db" => options.database(value),
            "username" | "userid" | "user" | "uid" => options.username(value),
            "password" | "pwd" => options.password(value),
            "sslmode" => options.ssl_mode(ssl_mode(value)?),
            "applicationname" => options.application_name(value),
            "maximumpoolsize" | "maxpoolsize" => {
                max_pool = number()?.max(1);
                options
            }
            // Pooling, timeouts, Include Error Detail and the like have no sqlx equivalent that changes behaviour.
            _ => options,
        };
    }
    Ok((options, max_pool))
}

fn ssl_mode(value: &str) -> Result<PgSslMode, ConnectionStringError> {
    Ok(match value.to_ascii_lowercase().as_str() {
        "disable" => PgSslMode::Disable,
        "allow" => PgSslMode::Allow,
        "prefer" => PgSslMode::Prefer,
        "require" => PgSslMode::Require,
        "verifyca" | "verify-ca" => PgSslMode::VerifyCa,
        "verifyfull" | "verify-full" => PgSslMode::VerifyFull,
        other => return Err(ConnectionStringError(format!("unknown SSL Mode '{other}'"))),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_npgsql_form_used_in_secrets_files() {
        let (options, max) = parse_connection_string(
            "Host=localhost;Port=5432;Database=leohr;Username=leohr;Password=x;Maximum Pool Size=7",
        )
        .unwrap();
        assert_eq!(options.get_host(), "localhost");
        assert_eq!(options.get_port(), 5432);
        assert_eq!(options.get_database(), Some("leohr"));
        assert_eq!(options.get_username(), "leohr");
        assert_eq!(max, 7);
    }
}
