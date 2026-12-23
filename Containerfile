FROM node:22-bookworm-slim AS web
WORKDIR /build/web
COPY web/package.json web/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY web/ .
RUN npm run build
FROM rust:1-bookworm AS backend
WORKDIR /build
COPY Cargo.toml Cargo.lock .
# Dependencies build on their own, so a change to Request doesn't compile them again.
RUN mkdir src && echo 'fn main() {}' > src/main.rs && cargo build --locked --release && rm -r src target/release/deps/request-*
COPY src/ src/
COPY migrations/ migrations/
RUN touch src/main.rs && cargo build --locked --release
FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ffmpeg && rm -rf /var/lib/apt/lists/*
RUN useradd --uid 10001 --create-home request && mkdir /data && chown request:request /data
WORKDIR /app
COPY --from=backend /build/target/release/request /usr/local/bin/request
COPY --from=web /build/web/build web/build
USER 10001
ENV REQUEST_BIND=0.0.0.0:8787 REQUEST_DATA_DIR=/data
EXPOSE 8787
ENTRYPOINT ["request"]
