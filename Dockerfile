# Stage 1: Build React frontend
FROM node:22-bookworm-slim AS web-builder
WORKDIR /app/web
COPY web/package*.json ./
RUN npm ci
COPY web/ ./
RUN npm run build

# Stage 2: Build single Rust binary with embedded web assets
FROM rust:1.85-bookworm AS rust-builder
WORKDIR /app
COPY Cargo.toml Cargo.lock* ./
COPY src/ ./src/
COPY --from=web-builder /app/web/dist ./web/dist
RUN cargo build --release

# Stage 3: Tiny runtime image for Linux VPS
FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends git ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=rust-builder /app/target/release/gitnook /usr/local/bin/gitnook

ENV GITNOOK_HTTP_ADDR=0.0.0.0:3000 \
    GITNOOK_SSH_ADDR=0.0.0.0:2222 \
    GITNOOK_DATA_DIR=/data

VOLUME ["/data"]
EXPOSE 3000 2222

CMD ["gitnook"]
