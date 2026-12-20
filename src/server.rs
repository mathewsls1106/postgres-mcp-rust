use futures::TryStreamExt;
use rmcp::{
    ServerHandler,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig},
    tool, tool_handler, tool_router,
};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{AssertSqlSafe, Column, Executor, PgPool, Row, SqlSafeStr, Statement};

use crate::{config::Config, db::row_to_json};

/// Primeras palabras permitidas en `execute_query`. Es solo un filtro de UX:
/// la garantía real es la transacción READ ONLY + `default_transaction_read_only`.
const ALLOWED_KEYWORDS: &[&str] = &["select", "with", "explain", "show", "values", "table"];

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetSchemaParams {
    /// Esquema a inspeccionar. Por defecto `public`.
    #[serde(default)]
    pub schema: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ExecuteQueryParams {
    /// Una única sentencia SQL de lectura (SELECT, WITH, EXPLAIN, SHOW, VALUES, TABLE).
    pub sql: String,
}

#[derive(Clone)]
pub struct PgExplorer {
    pool: PgPool,
    max_rows: usize,
    tool_router: ToolRouter<Self>,
}

impl PgExplorer {
    pub fn new(pool: PgPool, cfg: &Config) -> Self {
        Self {
            pool,
            max_rows: cfg.max_rows,
            tool_router: Self::tool_router(),
        }
    }
}

fn text_error(msg: impl Into<String>) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(msg)])
}

fn text_ok(msg: impl Into<String>) -> CallToolResult {
    CallToolResult::success(vec![ContentBlock::text(msg)])
}

/// Quita espacios y comentarios iniciales (`--` y `/* */`).
fn strip_leading_comments(mut s: &str) -> &str {
    loop {
        s = s.trim_start();
        if let Some(rest) = s.strip_prefix("--") {
            s = rest.find('\n').map_or("", |i| &rest[i + 1..]);
        } else if let Some(rest) = s.strip_prefix("/*") {
            s = rest.find("*/").map_or("", |i| &rest[i + 2..]);
        } else {
            return s;
        }
    }
}

/// Valida y normaliza la consulta. Devuelve la sentencia sin `;` final.
fn validate_sql(sql: &str) -> Result<&str, String> {
    let body = strip_leading_comments(sql);
    let body = body.trim_end().trim_end_matches(';').trim_end();
    if body.is_empty() {
        return Err("Error: la consulta está vacía.".into());
    }
    let first = body
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if !ALLOWED_KEYWORDS.contains(&first.as_str()) {
        return Err(format!(
            "Error: por motivos de seguridad solo se permiten consultas de lectura ({}).",
            ALLOWED_KEYWORDS.join(", ").to_uppercase()
        ));
    }
    Ok(body)
}

#[tool_router]
impl PgExplorer {
    /// Obtiene la lista de tablas y sus columnas de un esquema de PostgreSQL (por defecto `public`).
    #[tool(annotations(title = "Obtener esquema", read_only_hint = true))]
    async fn get_schema(
        &self,
        Parameters(params): Parameters<GetSchemaParams>,
    ) -> CallToolResult {
        let schema = params
            .schema
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "public".into());
        let query = r"
            SELECT 'Tabla: ' || table_name || E'\n' ||
                   string_agg('  - ' || column_name || ' (' || data_type || ')', E'\n' ORDER BY ordinal_position)
            FROM information_schema.columns
            WHERE table_schema = $1
            GROUP BY table_name ORDER BY table_name";

        match sqlx::query_scalar::<_, String>(query)
            .bind(&schema)
            .fetch_all(&self.pool)
            .await
        {
            Ok(rows) if rows.is_empty() => {
                text_ok(format!("No se encontraron tablas en el esquema '{schema}'."))
            }
            Ok(rows) => text_ok(rows.join("\n")),
            Err(e) => text_error(format!("Error al obtener el esquema: {e}")),
        }
    }

    /// Ejecuta una consulta SQL de solo lectura en PostgreSQL y devuelve los resultados en JSON
    /// (`columns`, `rows`, `row_count`, `truncated`). Solo una sentencia por llamada.
    /// Los resultados se limitan a un número máximo de filas; usa LIMIT para paginar.
    #[tool(annotations(title = "Ejecutar consulta", read_only_hint = true))]
    async fn execute_query(
        &self,
        Parameters(ExecuteQueryParams { sql }): Parameters<ExecuteQueryParams>,
    ) -> CallToolResult {
        let sql = match validate_sql(&sql) {
            Ok(s) => s,
            Err(msg) => return text_error(msg),
        };
        match self.run_read_only(sql).await {
            Ok(v) => text_ok(serde_json::to_string_pretty(&v).unwrap_or_default()),
            Err(e) => text_error(format!("Error al ejecutar la consulta SQL en Postgres: {e}")),
        }
    }
}

impl PgExplorer {
    async fn run_read_only(&self, sql: &str) -> Result<Value, sqlx::Error> {
        let mut conn = self.pool.acquire().await?;
        conn.execute("BEGIN TRANSACTION READ ONLY").await?;

        let result = async {
            let mut rows = Vec::new();
            let mut truncated = false;
            let mut columns: Option<Vec<String>> = None;
            {
                // Protocolo extendido (prepared): Postgres rechaza múltiples sentencias.
                let mut stream = sqlx::query(AssertSqlSafe(sql)).persistent(false).fetch(&mut *conn);
                while let Some(row) = stream.try_next().await? {
                    if rows.len() >= self.max_rows {
                        truncated = true;
                        break;
                    }
                    if columns.is_none() {
                        columns = Some(row.columns().iter().map(|c| c.name().to_string()).collect());
                    }
                    rows.push(Value::Object(row_to_json(&row)));
                }
            }
            let columns = match columns {
                Some(c) => c,
                None => (&mut *conn)
                    .prepare(AssertSqlSafe(sql).into_sql_str())
                    .await?
                    .columns()
                    .iter()
                    .map(|c| c.name().to_string())
                    .collect(),
            };
            Ok::<_, sqlx::Error>(json!({
                "columns": columns,
                "row_count": rows.len(),
                "truncated": truncated,
                "max_rows": self.max_rows,
                "rows": rows,
            }))
        }
        .await;

        // Nunca se hace COMMIT. Si el ROLLBACK falla, se descarta la conexión.
        if conn.execute("ROLLBACK").await.is_err() {
            conn.close_on_drop();
        }
        result
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for PgExplorer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("Postgres-Explorer", env!("CARGO_PKG_VERSION")))
            .with_instructions(
                "Servidor de solo lectura para PostgreSQL. Usa `get_schema` para conocer \
                 tablas y columnas y `execute_query` para ejecutar una consulta SELECT/WITH/EXPLAIN. \
                 Toda escritura es rechazada por la base de datos.",
            )
    }
}

#[cfg(test)]
mod tests {
    use super::validate_sql;

    #[test]
    fn accepts_read_queries() {
        for q in [
            "SELECT 1",
            "  select * from t;",
            "-- comentario\nWITH x AS (SELECT 1) SELECT * FROM x",
            "/* hola */ explain select 1",
            "TABLE users",
        ] {
            assert!(validate_sql(q).is_ok(), "{q}");
        }
        assert_eq!(validate_sql("SELECT 1 ;  ").unwrap(), "SELECT 1");
    }

    #[test]
    fn rejects_writes() {
        for q in [
            "INSERT INTO t VALUES (1)",
            "delete from t",
            "-- select\nDROP TABLE t",
            "/* select */ update t set a=1",
            "SET default_transaction_read_only = off",
            "",
            "   ;",
            "selectx 1",
        ] {
            assert!(validate_sql(q).is_err(), "{q}");
        }
    }
}
