# syntax=docker/dockerfile:1
FROM node:26-slim AS web
WORKDIR /web
RUN npm install --global pnpm@12.23.0
COPY web/package.json web/pnpm-lock.yaml ./
RUN pnpm install --frozen-lockfile
COPY web .
RUN pnpm build

FROM rust:1.100-slim-trixie AS server
RUN apt-get update && apt-get install -y --no-install-recommends cmake make gcc g++ libc6-dev
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src src
COPY --from=web /web/dist web/dist
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/app/target \
    cargo build --release --locked && cp target/release/otm /otm && mkdir /data

# No shell, no package manager, not root.
FROM gcr.io/distroless/cc-debian13:nonroot
COPY --from=server /otm /otm
COPY --from=server --chown=nonroot:nonroot /data /data
ENV OTM_DATA_DIR=/data
VOLUME /data
EXPOSE 8080 443 3478/udp 3478/tcp
HEALTHCHECK --interval=30s --timeout=5s --start-period=5s CMD ["/otm", "health"]
ENTRYPOINT ["/otm"]
