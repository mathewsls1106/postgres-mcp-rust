mod config;
mod db;
mod server;

use anyhow::Result;
use rmcp::{ServiceExt, transport::stdio};
use tracing_subscriber::EnvFilter;

use crate::{config::Config, server::PgExplorer};

#[tokio::main]
async fn main() -> Result<()> {
    let _ = dotenvy::dotenv();

    // stdout está reservado para JSON-RPC: los logs van a stderr.
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .init();

    let cfg = Config::from_env()?;
    let pool = db::connect(&cfg).await?;

    tracing::info!(host = %cfg.host, db = %cfg.database, "Iniciando servidor MCP Postgres-Explorer (stdio)");

    let service = PgExplorer::new(pool, &cfg).serve(stdio()).await?;
    service.waiting().await?;
    Ok(())
}
