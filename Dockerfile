# syntax=docker/dockerfile:1

# Stage 1: Build React frontend
FROM node:22-bookworm-slim AS web-builder
WORKDIR /app/web
COPY web/package*.json ./
RUN --mount=type=cache,target=/root/.npm npm ci
COPY web/ ./
RUN npm run build

# Stage 2: Build single Rust binary with embedded web assets
FROM rust:1-bookworm AS rust-builder
WORKDIR /app
COPY Cargo.toml Cargo.lock* ./
COPY src/ ./src/
COPY --from=web-builder /app/web/dist ./web/dist
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/app/target \
    rm -f /app/target/release/gitnook /app/target/release/deps/gitnook-* && \
    touch src/main.rs src/routes.rs && \
    cargo build --release && \
    cp /app/target/release/gitnook /usr/local/bin/gitnook

# Stage 3: Tiny runtime image for Linux VPS
FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends git ca-certificates gosu && rm -rf /var/lib/apt/lists/* \
    && useradd -r -u 1000 -m -s /usr/sbin/nologin gitnook
COPY --from=rust-builder /usr/local/bin/gitnook /usr/local/bin/gitnook
COPY scripts/docker-entrypoint.sh /usr/local/bin/docker-entrypoint.sh
RUN chmod +x /usr/local/bin/docker-entrypoint.sh

ENV GITNOOK_HTTP_ADDR=0.0.0.0:3000 \
    GITNOOK_SSH_ADDR=0.0.0.0:2222 \
    GITNOOK_DATA_DIR=/data

VOLUME ["/data"]
EXPOSE 3000 2222

ENTRYPOINT ["/usr/local/bin/docker-entrypoint.sh"]
CMD ["gitnook"]
