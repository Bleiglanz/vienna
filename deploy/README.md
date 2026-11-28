# Deploying VIENNA DISPATCH

The deployment files here are provided as a starting point and were **not executed** (answer G3).

## 1. Build on the build machine

```bash
cargo xtask bake all                 # needs network once; results in baked/
(cd frontend && npm ci && npm run build)
cargo build --release -p vienna-server
scp target/release/vienna-vrp server:/opt/vienna-vrp/
```

The binary embeds the UI and all baked assets; the server needs no network access and no other files.

## 2. PostgreSQL

Create a database and user, e.g. `vienna`/`vienna`. Migrations run automatically at startup. Without `DATABASE_URL` the server keeps sessions in memory (lost on restart).

## 3. Service

`/etc/vienna-vrp.env`:

```
DATABASE_URL=postgres://vienna:…@127.0.0.1:5432/vienna
BIND_ADDR=127.0.0.1:8080
TRUST_PROXY=1
MAX_CONCURRENT_SOLVES=2
SOLVER_THREADS=2
AUTHOR_NAME=…
AUTHOR_URL=…
IMPRINT_URL=…
```

Install `vienna-vrp.service` to `/etc/systemd/system/`, then `systemctl enable --now vienna-vrp`.

## 4. Reverse proxy and DNS

Point the DNS record at the host, then use `Caddyfile` (automatic TLS) or `nginx.conf` (with certbot). Both disable buffering for the SSE path `/api/v1/sessions/*/runs/*/events`, keep read timeouts ≥ 120 s, pass `X-Forwarded-For` (hence `TRUST_PROXY=1`) and never compress `/tiles/*` (PMTiles uses HTTP range requests).

## Sizing `MAX_CONCURRENT_SOLVES`

Each solve occupies about `SOLVER_THREADS` cores for its time limit (2–30 s). A good start is `cores / SOLVER_THREADS`. Runs beyond that queue FIFO; more than 8 waiting runs answer `429 busy`. Measured on an 8-core laptop: 20 sessions × 2 s solves with 2 slots complete in 20.1 s, peak RSS 367 MB.

## Imprint

A public website operated from Germany or Austria usually needs an imprint (Impressum). Set `IMPRINT_URL` (and `AUTHOR_NAME` / `AUTHOR_URL`); the About dialog links them.

## Container (optional)

`Dockerfile` (multi-stage: Node build → Rust build with `baked/` from the context → slim runtime) and the compose profile `app` (`docker compose --profile app up`) are provided but were not built or tested.
