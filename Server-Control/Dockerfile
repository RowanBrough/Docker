# syntax=docker/dockerfile:1
# Builds the whole dashboard into one small image.

# 1. Build the Vue front end.
FROM node:22-bookworm-slim AS web
WORKDIR /web
COPY frontend/package.json frontend/package-lock.json ./
# The cache mount keeps downloaded packages between builds.
RUN --mount=type=cache,target=/root/.npm npm ci
COPY frontend/ ./
RUN npm run build

# 2. Build the Rust back end.
FROM rust:1-bookworm AS api
WORKDIR /api
COPY backend/ ./
# Cache mounts keep downloaded crates and already-compiled dependencies
# between builds, so only our own code is recompiled after a change.
# The first build is still slow (several minutes); later ones are quick.
# The target folder lives in the cache, so copy the program out of it.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/api/target \
    cargo build --release \
 && cp target/release/server-control /server-control

# 3. Small runtime image with just the program, the web files and templates.
FROM debian:bookworm-slim
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates \
 && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=api /server-control /app/server-control
COPY --from=web /web/dist /app/frontend/dist
COPY templates /app/templates
ENV SC_BIND=0.0.0.0:8090 \
    SC_DATA_DIR=/data \
    SC_TEMPLATES_DIR=/app/templates \
    SC_STATIC_DIR=/app/frontend/dist
EXPOSE 8090
CMD ["/app/server-control"]
