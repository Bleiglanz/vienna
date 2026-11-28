# Multi-stage image (provided, not built or verified — answer G3).
# Expects `baked/` to be present in the build context (run `cargo xtask bake all` first).
FROM node:22-bookworm-slim AS ui
WORKDIR /src/frontend
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci
COPY frontend/ ./
RUN npm run build

FROM rust:1-bookworm AS server
WORKDIR /src
COPY . .
COPY --from=ui /src/frontend/dist ./frontend/dist
RUN cargo build --release -p vienna-server --bin vienna-vrp

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=server /src/target/release/vienna-vrp /usr/local/bin/vienna-vrp
ENV BIND_ADDR=0.0.0.0:8080
EXPOSE 8080
USER nobody
ENTRYPOINT ["/usr/local/bin/vienna-vrp"]
