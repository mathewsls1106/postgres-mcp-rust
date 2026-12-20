# 🐘 Postgres-Explorer MCP Server (Rust)

Servidor MCP escrito en Rust ([`rmcp`](https://crates.io/crates/rmcp) + [`sqlx`](https://crates.io/crates/sqlx)) que permite a **Claude Code** y **OpenCode** (o cualquier cliente MCP) explorar y consultar una base de datos PostgreSQL de forma segura (**solo lectura**).

Port de [mathewsls/mcp-postgresql](https://github.com/mathewsls/mcp-postgresql) (Python). Usa las mismas variables de entorno, así que un `.env` existente funciona sin cambios.

---

## ✅ Requisitos

- 🗄️ PostgreSQL accesible desde la máquina donde corre el servidor
- 🐳 Docker **o** 🦀 Rust >= 1.88 (edition 2024)
- Un cliente MCP: [Claude Code](https://docs.claude.com/en/docs/claude-code) u [OpenCode](https://opencode.ai)

---

## 🔐 Variables de entorno

Crea un archivo `.env` (puedes copiar `.env.example`):

```env
DB_HOST=localhost
DB_NAME=name_example
DB_USER=user_example
DB_PASSWORD=password_example
DB_PORT=5432
```

| Variable               | Obligatoria | Por defecto | Descripción                                                          |
|------------------------|-------------|-------------|----------------------------------------------------------------------|
| `DB_HOST`              | no          | `localhost` | Host de PostgreSQL                                                   |
| `DB_PORT`              | no          | `5432`      | Puerto                                                               |
| `DB_NAME`              | **sí**      | —           | Base de datos                                                        |
| `DB_USER`              | **sí**      | —           | Usuario                                                              |
| `DB_PASSWORD`          | **sí**      | —           | Contraseña                                                           |
| `DB_SSLMODE`           | no          | `prefer`    | `disable`, `allow`, `prefer`, `require`, `verify-ca`, `verify-full`  |
| `MAX_ROWS`             | no          | `500`       | Máximo de filas que devuelve `execute_query`                         |
| `STATEMENT_TIMEOUT_MS` | no          | `15000`     | Tiempo máximo por consulta (ms)                                      |
| `RUST_LOG`             | no          | `info`      | Nivel de logs (`error`, `warn`, `info`, `debug`). Se escriben en stderr |

> ⚠️ **Nunca subas el `.env` a git.** Ya está en `.gitignore` y `.dockerignore`.

El servidor lee el `.env` del **directorio de trabajo** desde donde se lanza (o las variables que le pase el cliente MCP / Docker).

---

## 🏗️ Instalación

### 🐳 Opción A — Docker (recomendado)

```bash
git clone https://github.com/mathewsls1106/postgres-mcp-rust.git
cd postgres-mcp-rust
docker build -t mi-mcp-postgres-rs .
```

Imagen final: ~48 MB (distroless, usuario no root).

### 🦀 Opción B — Binario nativo

```bash
git clone https://github.com/mathewsls1106/postgres-mcp-rust.git
cd postgres-mcp-rust
cargo build --release
# binario: target/release/postgres-mcp
```

Opcional, para tenerlo en el `PATH`:

```bash
cargo install --path .
# queda en ~/.cargo/bin/postgres-mcp
```

---

## 🤖 Configuración en Claude Code

Claude Code lee los servidores MCP del archivo **`.mcp.json` en la raíz del proyecto** (scope `project`, se comparte con el equipo vía git) o de tu configuración de usuario (scopes `local` / `user`, solo en tu máquina).

### 🐳 Con Docker — `.mcp.json`

```json
{
  "mcpServers": {
    "postgres-explorer": {
      "command": "docker",
      "args": [
        "run", "-i", "--rm",
        "--network", "host",
        "--env-file", "/ruta/absoluta/hacia/tu/proyecto/.env",
        "mi-mcp-postgres-rs"
      ]
    }
  }
}
```

### 🦀 Con binario — `.mcp.json`

```json
{
  "mcpServers": {
    "postgres-explorer": {
      "command": "/ruta/absoluta/postgres-mcp-rust/target/release/postgres-mcp",
      "env": {
        "DB_HOST": "localhost",
        "DB_PORT": "5432",
        "DB_NAME": "${DB_NAME}",
        "DB_USER": "${DB_USER}",
        "DB_PASSWORD": "${DB_PASSWORD}"
      }
    }
  }
}
```

> 💡 Claude Code expande `${VAR}` (y `${VAR:-valor_por_defecto}`) en `.mcp.json` con las variables de tu shell. Así puedes versionar `.mcp.json` **sin** escribir la contraseña en él.

### ⌨️ Con la CLI (`claude mcp add`)

En vez de editar el JSON a mano:

```bash
# Docker, scope proyecto (escribe .mcp.json)
claude mcp add postgres-explorer --scope project -- \
  docker run -i --rm --network host --env-file "$PWD/.env" mi-mcp-postgres-rs

# Binario, solo para ti (scope local)
claude mcp add postgres-explorer \
  -e DB_HOST=localhost -e DB_PORT=5432 -e DB_NAME=mi_bd -e DB_USER=lector -e DB_PASSWORD=secreto \
  -- /ruta/absoluta/target/release/postgres-mcp
```

Scopes: `local` (por defecto, solo tú en este proyecto), `project` (`.mcp.json`, compartido), `user` (todos tus proyectos).

### ✔️ Verificar en Claude Code

```bash
claude mcp list            # debe aparecer postgres-explorer ✓ Connected
claude mcp get postgres-explorer
```

Dentro de la sesión: `/mcp` muestra el estado y las herramientas.

### 📝 A tener en cuenta (Claude Code)

- Los servidores de un `.mcp.json` de proyecto piden **aprobación** la primera vez que abres Claude Code en ese proyecto.
- Las herramientas aparecen como `mcp__postgres-explorer__get_schema` y `mcp__postgres-explorer__execute_query`. Para no confirmar cada consulta puedes permitirlas en `.claude/settings.json`:
  ```json
  {
    "permissions": {
      "allow": [
        "mcp__postgres-explorer__get_schema",
        "mcp__postgres-explorer__execute_query"
      ]
    }
  }
  ```
- Si la base tarda en responder al arrancar, sube el timeout de inicio: `MCP_TIMEOUT=20000 claude`.
- Tras reconstruir la imagen o el binario, reinicia Claude Code (o reconecta desde `/mcp`).

---

## 🟢 Configuración en OpenCode

OpenCode lee `opencode.json` (o `opencode.jsonc`) en la **raíz del proyecto**, o la configuración global en `~/.config/opencode/opencode.json`. Los servidores MCP van en la clave `mcp`, con `type: "local"` y el comando como **arreglo**.

### 🐳 Con Docker — `opencode.json`

```json
{
  "$schema": "https://opencode.ai/config.json",
  "mcp": {
    "postgres-explorer": {
      "type": "local",
      "command": [
        "docker", "run", "-i", "--rm",
        "--network", "host",
        "--env-file", "/ruta/absoluta/hacia/tu/proyecto/.env",
        "mi-mcp-postgres-rs"
      ],
      "enabled": true
    }
  }
}
```

### 🦀 Con binario — `opencode.json`

```json
{
  "$schema": "https://opencode.ai/config.json",
  "mcp": {
    "postgres-explorer": {
      "type": "local",
      "command": ["/ruta/absoluta/postgres-mcp-rust/target/release/postgres-mcp"],
      "enabled": true,
      "environment": {
        "DB_HOST": "localhost",
        "DB_PORT": "5432",
        "DB_NAME": "{env:DB_NAME}",
        "DB_USER": "{env:DB_USER}",
        "DB_PASSWORD": "{env:DB_PASSWORD}"
      }
    }
  }
}
```

> 💡 OpenCode usa `environment` (no `env`) y sustituye `{env:VAR}` con variables de tu shell; también admite `{file:ruta}` para leer un secreto desde un archivo.

### ✔️ Verificar en OpenCode

```bash
opencode mcp list
```

### 📝 A tener en cuenta (OpenCode)

- `command` es **un arreglo** (comando + argumentos juntos), a diferencia de Claude Code que separa `command` y `args`.
- Las variables van en `environment`, no en `env`.
- `"enabled": false` desactiva el servidor sin borrar la configuración.
- Las herramientas aparecen con prefijo del servidor (`postgres-explorer_get_schema`, `postgres-explorer_execute_query`). Puedes controlarlas en la sección `tools` / `permission` de `opencode.json`.
- Tras reconstruir la imagen o el binario, reinicia OpenCode.

---

## 🛠️ Herramientas disponibles

| Herramienta     | Parámetros                      | Descripción                                                     |
|-----------------|---------------------------------|-----------------------------------------------------------------|
| `get_schema`    | `schema` (opcional, `public`)   | 📋 Lista las tablas y sus columnas del esquema                  |
| `execute_query` | `sql`                           | 🔍 Ejecuta **una** consulta de lectura y devuelve JSON          |

Ejemplo de respuesta de `execute_query`:

```json
{
  "columns": ["id", "nombre", "creado"],
  "row_count": 2,
  "truncated": false,
  "max_rows": 500,
  "rows": [
    { "id": 1, "nombre": "Ana",  "creado": "2026-12-20T10:00:00+00:00" },
    { "id": 2, "nombre": "Luis", "creado": "2026-12-20T11:30:00+00:00" }
  ]
}
```

- `truncated: true` indica que había más de `MAX_ROWS` filas: usa `LIMIT`/`OFFSET` o agrega filtros.
- `numeric` se devuelve como string (sin perder precisión); fechas en ISO 8601; `bytea` como `\x…`; `json`/`jsonb` como JSON.
- Tipos sin conversión (p. ej. `inet`, `interval`) salen como `"<tipo no soportado: …; usa ::text en la consulta>"`: castea con `::text`.

---

## 🔒 Seguridad

Capas, de la más débil a la más fuerte:

1. **Filtro de palabra inicial**: solo `SELECT`, `WITH`, `EXPLAIN`, `SHOW`, `VALUES`, `TABLE` (ignora comentarios iniciales). Es ayuda de UX, no la garantía.
2. **Una sola sentencia**: se usa el protocolo extendido (prepared statement); Postgres rechaza `SELECT 1; DROP TABLE t`.
3. **Transacción `READ ONLY` + `ROLLBACK` siempre**: cada consulta corre en `BEGIN TRANSACTION READ ONLY` y nunca se hace `COMMIT`. Además la sesión arranca con `default_transaction_read_only=on`. Un `WITH d AS (DELETE …) SELECT …` lo rechaza la base de datos.
4. **`statement_timeout`** y **límite de filas** contra consultas costosas.

> ⚠️ **Muy recomendado:** conectar con un usuario de Postgres que **solo tenga permisos de lectura**. Las capas anteriores impiden escribir, pero **no** impiden leer datos sensibles: la IA verá todo lo que ese usuario pueda ver.

```sql
CREATE ROLE ia_lector LOGIN PASSWORD 'cambia_esto';
GRANT CONNECT ON DATABASE mi_bd TO ia_lector;
GRANT USAGE ON SCHEMA public TO ia_lector;
GRANT SELECT ON ALL TABLES IN SCHEMA public TO ia_lector;
ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT SELECT ON TABLES TO ia_lector;
-- opcional: ocultar tablas sensibles
REVOKE SELECT ON public.usuarios_credenciales FROM ia_lector;
```

**No apuntes a producción** con un usuario administrador.

---

## 🧩 Problemas frecuentes

| Síntoma | Causa / solución |
|---|---|
| `falta la variable de entorno DB_NAME` | El `.env` no se encontró. Con Docker usa ruta **absoluta** en `--env-file`; con binario, pon las variables en `env` / `environment`. |
| `Connection refused` desde Docker | `--network host` solo funciona en **Linux**. En macOS/Windows quita `--network host` y usa `DB_HOST=host.docker.internal`. |
| `localhost` no conecta desde Docker sin `--network host` | Dentro del contenedor `localhost` es el propio contenedor. Usa `host.docker.internal` o la IP/host real. |
| Error TLS / SSL | Ajusta `DB_SSLMODE` (`disable` para local, `require`/`verify-full` para nube). |
| `canceling statement due to statement timeout` | Consulta muy lenta: agrega filtros/`LIMIT` o sube `STATEMENT_TIMEOUT_MS`. |
| El cliente no ve las herramientas | Revisa `claude mcp list` / `opencode mcp list` y los logs (stderr). Sube detalle con `RUST_LOG=debug`. |
| Respuesta JSON-RPC corrupta | Nada debe escribir en stdout salvo el protocolo; los logs ya van a stderr. No envuelvas el comando en scripts que impriman en stdout. |

---

## ⚡ Benchmark: Python vs Rust

Comparación contra la versión Python ([mathewsls/mcp-postgresql](https://github.com/mathewsls/mcp-postgresql), FastMCP + psycopg), ejecutando ambos servidores en nativo por stdio contra el mismo PostgreSQL 17 local (tabla `clientes` con 100.000 filas + 31 tablas). 100 iteraciones por escenario (30 en el de 10k filas), mediana (p50). Rust en `--release` con `MAX_ROWS=100000` para que no recorte resultados.

| Métrica | Python | Rust | Mejora |
|---|---:|---:|---:|
| Arranque hasta `initialize` (mediana de 10) | 367 ms | **3.9 ms** | ~95x |
| Memoria RSS en reposo | 64 MB | **8 MB** | 8x |
| Memoria RSS pico | 83 MB | **56 MB** | 1.5x |
| `get_schema` (31 tablas) | 23.2 ms | **1.3 ms** | 18x |
| `SELECT` 1 fila por PK | 17.2 ms | **0.25 ms** | ~68x |
| `SELECT` 500 filas | 20.6 ms | **5.0 ms** | 4x |
| `SELECT` 10.000 filas | 42.5 ms | **38.7 ms** | 1.1x |
| Agregación sobre 100k filas | 35.9 ms | **16.2 ms** | 2.2x |
| Ráfaga de 50 consultas concurrentes (500 filas c/u) | 952 ms | **52 ms** | 18x |
| Imagen Docker | 494 MB | **48 MB** | 10x |

**Por qué la diferencia:**

- **Pool de conexiones**: Python abre una conexión nueva a Postgres en cada llamada; Rust reutiliza un pool (`sqlx`). Por eso las consultas pequeñas pasan de ~17 ms a menos de 1 ms.
- **Concurrencia**: Python atiende las peticiones prácticamente en serie; Rust las reparte entre las conexiones del pool.
- **Arranque**: sin intérprete ni imports, el binario responde en milisegundos (importante porque el cliente MCP lanza el servidor en cada sesión).
- **Consultas grandes**: con 10k filas casi empatan; domina serializar y transmitir los datos.

**Tamaño de respuesta:** con 10k filas Rust devuelve ~2.1 MB (JSON con indentación y nombres de columna por fila) frente a ~1.6 MB de Python (texto separado por comas, sin tipos ni `NULL` distinguibles). Más bytes = más tokens para la IA.

**Limitaciones:** una sola máquina, Postgres en localhost (con una base remota la latencia de red pesa más y el pool de Rust gana aún más), Python 3.14 del sistema.

### Reproducir

```bash
# 1. Postgres de prueba con datos
docker run -d --name pg-bench -e POSTGRES_PASSWORD=test -p 5433:5432 postgres:17
docker exec -i pg-bench psql -U postgres <<'SQL'
CREATE TABLE clientes (id serial primary key, nombre text, email text, saldo numeric(12,2), creado timestamptz default now(), activo bool);
INSERT INTO clientes (nombre,email,saldo,activo)
  SELECT 'cliente '||g, 'c'||g||'@x.com', (g*1.37)::numeric(12,2), g%2=0 FROM generate_series(1,100000) g;
DO $$ BEGIN FOR i IN 1..30 LOOP EXECUTE format('CREATE TABLE tabla_%s (id int, a text, b int, c date, d jsonb)', i); END LOOP; END $$;
ANALYZE;
SQL

# 2. Versión Python
git clone https://github.com/mathewsls/mcp-postgresql /tmp/py-mcp && (cd /tmp/py-mcp && uv sync --frozen)

# 3. Versión Rust
cargo build --release

# 4. Ejecutar
python3 bench/bench.py /tmp/py-mcp target/release/postgres-mcp resultados.json

# 5. Limpiar
docker rm -f pg-bench
```

---

## 🧪 Desarrollo

```bash
cargo test                              # tests unitarios
cargo clippy --all-targets -- -D warnings
npx @modelcontextprotocol/inspector ./target/release/postgres-mcp   # probar a mano
```

Estructura:

```
src/
├── main.rs     # arranque, logs a stderr, transporte stdio
├── config.rs   # variables de entorno → PgConnectOptions
├── db.rs       # pool sqlx y conversión fila → JSON
└── server.rs   # tools MCP (get_schema, execute_query) y validación
bench/
└── bench.py    # benchmark Python vs Rust
```
