use std::{env, str::FromStr};

use anyhow::{Context, Result};
use sqlx::postgres::{PgConnectOptions, PgSslMode};

/// Configuración leída de variables de entorno (mismos nombres que la versión Python).
#[derive(Debug, Clone)]
pub struct Config {
    pub host: String,
    pub port: u16,
    pub database: String,
    pub user: String,
    pub password: String,
    pub ssl_mode: PgSslMode,
    /// Máximo de filas devueltas por `execute_query`.
    pub max_rows: usize,
    /// `statement_timeout` en milisegundos aplicado a cada conexión.
    pub statement_timeout_ms: u64,
}

fn required(key: &str) -> Result<String> {
    env::var(key).with_context(|| format!("falta la variable de entorno {key}"))
}

fn optional<T: FromStr>(key: &str, default: T) -> Result<T>
where
    T::Err: std::fmt::Display,
{
    match env::var(key) {
        Ok(v) if !v.trim().is_empty() => v
            .trim()
            .parse()
            .map_err(|e| anyhow::anyhow!("valor inválido para {key}: {e}")),
        _ => Ok(default),
    }
}

impl Config {
    pub fn from_env() -> Result<Self> {
        let ssl_mode = match env::var("DB_SSLMODE") {
            Ok(v) if !v.trim().is_empty() => v
                .parse()
                .map_err(|e| anyhow::anyhow!("valor inválido para DB_SSLMODE: {e}"))?,
            _ => PgSslMode::Prefer,
        };

        Ok(Self {
            host: optional("DB_HOST", "localhost".to_string())?,
            port: optional("DB_PORT", 5432)?,
            database: required("DB_NAME")?,
            user: required("DB_USER")?,
            password: required("DB_PASSWORD")?,
            ssl_mode,
            max_rows: optional("MAX_ROWS", 500)?,
            statement_timeout_ms: optional("STATEMENT_TIMEOUT_MS", 15_000)?,
        })
    }

    pub fn connect_options(&self) -> PgConnectOptions {
        PgConnectOptions::new()
            .host(&self.host)
            .port(self.port)
            .database(&self.database)
            .username(&self.user)
            .password(&self.password)
            .ssl_mode(self.ssl_mode)
            .application_name("postgres-mcp")
            // Equivalente a options='-c default_transaction_read_only=on' de la versión Python.
            .options([
                ("default_transaction_read_only", "on".to_string()),
                ("statement_timeout", self.statement_timeout_ms.to_string()),
            ])
    }
}
