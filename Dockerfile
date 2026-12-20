# ---- build ----
FROM rust:1-slim AS builder
WORKDIR /app

# Cachea dependencias: compila un main vacío primero.
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo "fn main() {}" > src/main.rs \
    && cargo build --release --locked \
    && rm -rf src

COPY src ./src
RUN touch src/main.rs && cargo build --release --locked

# ---- runtime ----
FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=builder /app/target/release/postgres-mcp /usr/local/bin/postgres-mcp
ENTRYPOINT ["/usr/local/bin/postgres-mcp"]
