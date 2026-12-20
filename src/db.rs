use std::time::Duration;

use anyhow::Result;
use serde_json::{Map, Value, json};
use sqlx::{
    Column, PgPool, Row, TypeInfo, ValueRef,
    postgres::{PgPoolOptions, PgRow},
};

use crate::config::Config;

pub async fn connect(cfg: &Config) -> Result<PgPool> {
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .acquire_timeout(Duration::from_secs(10))
        // Conexión perezosa: el servidor MCP arranca aunque la BD aún no esté disponible.
        .connect_lazy_with(cfg.connect_options());
    Ok(pool)
}

/// Convierte una fila de Postgres en un objeto JSON según el tipo de cada columna.
pub fn row_to_json(row: &PgRow) -> Map<String, Value> {
    let mut obj = Map::with_capacity(row.columns().len());
    for (i, col) in row.columns().iter().enumerate() {
        obj.insert(col.name().to_string(), cell_to_json(row, i));
    }
    obj
}

fn cell_to_json(row: &PgRow, i: usize) -> Value {
    let Ok(raw) = row.try_get_raw(i) else {
        return Value::Null;
    };
    if raw.is_null() {
        return Value::Null;
    }
    let type_name = raw.type_info().name().to_ascii_uppercase();

    macro_rules! get {
        ($t:ty) => {
            row.try_get::<$t, _>(i).ok()
        };
    }

    let value = match type_name.as_str() {
        "BOOL" => get!(bool).map(Value::from),
        "INT2" => get!(i16).map(Value::from),
        "INT4" => get!(i32).map(Value::from),
        "INT8" => get!(i64).map(Value::from),
        "OID" => get!(sqlx::postgres::types::Oid).map(|o| Value::from(o.0)),
        "FLOAT4" => get!(f32).map(|f| json!(f)),
        "FLOAT8" => get!(f64).map(|f| json!(f)),
        // NUMERIC como string para no perder precisión.
        "NUMERIC" => get!(rust_decimal::Decimal).map(|d| Value::String(d.to_string())),
        "UUID" => get!(uuid::Uuid).map(|u| Value::String(u.to_string())),
        "JSON" | "JSONB" => get!(Value),
        "DATE" => get!(chrono::NaiveDate).map(|d| Value::String(d.to_string())),
        "TIME" => get!(chrono::NaiveTime).map(|t| Value::String(t.to_string())),
        "TIMESTAMP" => get!(chrono::NaiveDateTime).map(|t| Value::String(t.to_string())),
        "TIMESTAMPTZ" => {
            get!(chrono::DateTime<chrono::Utc>).map(|t| Value::String(t.to_rfc3339()))
        }
        "BYTEA" => get!(Vec<u8>).map(|b| {
            let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
            Value::String(format!("\\x{hex}"))
        }),
        "TEXT[]" | "VARCHAR[]" | "NAME[]" | "BPCHAR[]" => get!(Vec<String>).map(Value::from),
        "INT2[]" => get!(Vec<i16>).map(Value::from),
        "INT4[]" => get!(Vec<i32>).map(Value::from),
        "INT8[]" => get!(Vec<i64>).map(Value::from),
        "BOOL[]" => get!(Vec<bool>).map(Value::from),
        "UUID[]" => get!(Vec<uuid::Uuid>)
            .map(|v| Value::from(v.iter().map(|u| u.to_string()).collect::<Vec<_>>())),
        _ => get!(String).map(Value::String).or_else(|| unchecked_text(row, i)),
    };

    value.unwrap_or_else(|| Value::String(format!("<tipo no soportado: {type_name}; usa ::text en la consulta>")))
}

/// Tipos sin decodificador (p. ej. ENUM definidos por el usuario) cuyo formato binario es
/// texto UTF-8 legible. Se descarta si contiene caracteres de control (formato binario real).
fn unchecked_text(row: &PgRow, i: usize) -> Option<Value> {
    let bytes: Vec<u8> = row.try_get_unchecked::<Vec<u8>, _>(i).ok()?;
    let s = String::from_utf8(bytes).ok()?;
    (!s.chars().any(char::is_control)).then_some(Value::String(s))
}
