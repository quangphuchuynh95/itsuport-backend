# B08 — Deployment

One host runs the whole product with Docker Compose. This repository owns the deployment files.

## 1. Containers

| Service | Image | Role |
|---|---|---|
| `migrate` | `itsuport-backend` | runs `app migrate` and exits; `app` waits for it |
| `app` | `itsuport-backend` ([`deploy/Dockerfile`](../deploy/Dockerfile)) | API, WebSocket, workers; non-root, no published port |
| `caddy` | `itsuport-frontend` (built in the frontend repository) | HTTPS, the SPA, proxy to `app` with [`deploy/Caddyfile`](../deploy/Caddyfile) |

- **Run exactly one `app`.** Never scale it: SQLite and the live sockets assume one process.
- S3, SMTP and the AI provider are external services.

## 2. Install or upgrade

1. In the frontend checkout: `docker build -f deploy/Dockerfile -t itsuport-frontend .`
2. Here, on the first install: copy `config.server.example.toml` to `config.toml`, and put `DOMAIN` and the
   [secrets](A02-errors-config-logging.md#12-overrides-from-the-environment) in `.env` (mode `0600`). `config.toml` must be
   readable by the container's user (uid 10001).
3. `docker compose up -d --build --wait`

Migrations run while the old `app` may still be serving, so they must be backward compatible ([B09 §3](B09-sqlite.md#3-migrations)).

## 3. Volumes

| Volume | Holds |
|---|---|
| `db` | the SQLite file with its `-wal` and `-shm` files; must be on a local disk |
| `caddy-data`, `caddy-config` | certificates and Caddy state |

## 4. Known risk: no backups

Backup and restore are deferred. **Losing the `db` volume loses every ticket, conversation and user.** Never run
`docker compose down -v` on a server.

## 5. Caddy

- `/api/*`, `/ws/*`, `/healthz` and `/readyz` go to `app`; other paths serve the SPA.
- Hashed assets are cached for a year. The SPA shell is always revalidated.
- Before go-live, restrict the health paths to trusted addresses.
- Change the Content-Security-Policy together with the frontend change that needs it.
