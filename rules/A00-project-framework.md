# A00 — Project framework

The itsuport backend: one Rust binary with the REST API, the intake WebSocket and the background workers.
The [product plan](../docs/product-plan.md) defines the features.

## 1. Tech stack

Rust stable, edition 2024. Every dependency is pinned once in the root `[workspace.dependencies]`; crates list
only what they use ([A01 §8](A01-dev-environment.md#8-dependencies)).

| Concern | Choice | Notes |
|---|---|---|
| Async runtime | `tokio` | |
| HTTP | `axum`, `tower`, `tower-http` | WebSockets through axum |
| Database | SQLite (WAL), `sqlx` | no ORM; [B09](B09-sqlite.md) |
| Serialization | `serde`, `serde_json` | snake_case on the wire |
| Errors | `thiserror` | `anyhow` only in `main.rs`, commands and tests |
| Config | `figment` (TOML + env), `dotenvy` | [A02 §1](A02-errors-config-logging.md#1-configuration) |
| Logging | `tracing`, `tracing-subscriber` | JSON in production, pretty in dev |
| Passwords | argon2id | [B02](B02-auth-rbac.md) |
| Mail | `lettre` | invites and password resets only |
| Object storage | any S3-compatible store, `rust-s3` | [B04](B04-storage.md) |
| AI | `anthropic` (official SDK) | [B07](B07-ai-and-knowledge.md) |
| Metrics | `metrics`, `metrics-exporter-prometheus` | `/metrics` on `server.metrics_port`, loopback only |
| Wire types | `ts-rs` | [B01 §7](B01-api-conventions.md#7-typescript-types) |
| CLI | `clap` | §6 |
| Testing | `cargo-nextest`, `rstest`, `tempfile`, `tokio-tungstenite` | §5 |

Out of scope: PostgreSQL, Redis, message brokers, a vector database, microservices and SSR.

## 2. Architecture principles

- Modular monolith, one process, one instance. Each domain owns its adapters, logic, data access and tests.
- Dependencies flow from routes through handlers, services and repositories.
- REST, WebSocket commands and jobs share the services. Services use domain types, never axum types.
- A module calls the public service traits of the modules below it (§3.2). A module above reacts to a change
  below through an [event](B03-jobs-and-events.md#5-events), never by being called from below.
- Every third-party service sits behind an abstraction (§2.1).
- `src/state` is the composition root. Each module has a services struct (`TicketServices`, …) which is the state of its
  routes and jobs. Only the app crate names `AppState`.
- Every endpoint declares its guard ([B02 §5](B02-auth-rbac.md#5-guards)).

### 2.1 Third-party services

**Every call to a third-party service goes through a trait we own, so that any compatible service can replace it.** SQLite is
the only exception.

| Service | Trait | Adapters |
|---|---|---|
| AI | `AiProvider` in `crates/integrations/src/ai` | `anthropic`, `fake` |
| Object storage | `ObjectStorage` in `crates/core/src/storage` | `s3`, `local` |
| Mail | `Mailer` in `crates/core/src/mail` | `smtp`, `log` |

- Describe what the app needs, not what one vendor offers. Methods take and return our types.
- Vendor SDK types, names, error texts and special cases stay inside the adapter. It maps each failure to our error type,
  which says whether a retry can help.
- The `driver` key of the service's config table picks the adapter. One `build()` function reads it; nothing else does.
- Modules receive `Arc<dyn Trait>` from the composition root and never name an adapter.
- Mask user text with `core::masking` before it goes to an external service ([B07 §3](B07-ai-and-knowledge.md#3-privacy-and-failure)).
  Mail is exempt: it holds only our own texts, and its links must work.
- Every trait has an adapter that needs no network, for tests and development.
- All adapters of a trait pass the same contract tests.
- A new service is a new adapter and a new `driver` value. If a module must change too, fix the trait first.

## 3. Folder structure

| Path | Responsibility |
| --- | --- |
| `src/main.rs`, `src/cli/`, `src/commands/` | CLI dispatch and command entry points |
| `src/app/`, `src/state/`, `src/server/` | Router, health, composition root, listener |
| `src/modules/mod.rs` | The registries: routes, wire types, jobs and permissions |
| `crates/core/` | Cross-cutting code without business logic: config, database, errors, middleware, telemetry |
| `crates/integrations/` | Third-party client traits and implementations |
| `crates/migration/` | SQL migrations, embedded in the binary |
| `crates/<module>/` | One domain module (§3.1) |
| `tests/integration/` | Router integration tests, one binary; `common/` holds shared setup |
| `typescript/` | Exported wire types, committed |
| `knowledge/` | Approved documents for the AI ([B07 §4](B07-ai-and-knowledge.md#4-knowledge)) |
| `docs/`, `playbooks/`, `manuals/`, `backlogs/` | Product plan, operating procedures, guides for client developers, ideas |

### 3.1 Layout of one module

A module's `src/` is layer-first: one folder per layer, one file per resource, so a path is always
`crates/<module>/src/<layer>/<resource>.rs`. Create a layer with its first file.

| Path | Responsibility | Must not |
|---|---|---|
| `lib.rs` | the services struct, `routes()`, `register_jobs()`, `subscribe()`, `ts_types()`, re-exports | contain logic |
| `permissions.rs` | the module's permission keys | |
| `events.rs` | the events the module publishes | |
| `routes/` | paths, methods and guards | contain logic |
| `handlers/` | parse input, call the service, map output | touch the DB or contain business rules |
| `ws/` | the same role for WebSocket commands (`chat` only) | touch the DB or contain business rules |
| `dto/` | wire shapes and their validation | contain logic beyond conversions |
| `service/` | business rules, transactions, enqueued side effects | use axum types |
| `repository/` | SQL and the rows it reads | contain business rules |
| `jobs/` | the module's jobs | |

- Layers are private in `lib.rs`; other crates use its re-exports.
- Module roots are always `x/mod.rs`; `#[path]` is not used. A file becomes a folder when it reaches its row limit
  or gains unit tests.
- A sub-feature with its own handlers is a resource named `<parent>_<feature>`.

### 3.2 Crates and layers

Cargo rejects cycles, so `[dependencies]` is the layering. Every module may use `core` and `integrations`.
Packages are named `itsuport-<crate>`.

| Crate | Holds | May depend on |
|---|---|---|
| `core` | §3 | nothing of the workspace |
| `migration` | | nothing of the workspace |
| `integrations` | AI provider trait and adapters | core |
| `identity` | users, sign-in, sessions, roles | |
| `projects` | projects, repositories, members, access | identity |
| `taxonomy` | areas, categories, priorities | projects |
| `knowledge` | documents and search | |
| `attachments` | uploads and downloads | identity |
| `tickets` | lifecycle, activity, list and board | identity, projects, taxonomy, attachments |
| `chat` | conversations, WebSocket, AI intake | everything above |
| `itsuport-backend` (root) | the app | everything |

A new edge goes into this table in the same change.

## 4. Naming and limits

- Rust files and modules are `snake_case`; crate folders are kebab-case. Use the product plan's domain terms
  in paths, types, tables and the API.
- Use English in code, comments, documentation, logs and error messages.

| Limit | Production code | Test code |
|---|---|---|
| Rows per `.rs` file | 300 | 500 |
| Statements per function | 50 | 80 |
| Characters per line | 120 | 120 |

- Test code is `tests/`, any `tests.rs` / `*_tests.rs` file and `test_builders.rs`.
- `scripts/check-size.sh` checks rows and width. Clippy's `too_many_lines` stands in for statements
  (65 lines, 100 in tests). `scripts/size-baseline.txt` stays empty: split a file instead of listing it.
- Table names are in the [product plan §10](../docs/product-plan.md#10-persistence-storage-and-background-jobs).

## 5. Testing

Add unit tests for new or changed logic. Cover each rule, branch, error and boundary; there is no percentage target.

| What | How |
|---|---|
| Services | unit; a migrated temporary database, fake adapters and clock; happy and error paths |
| Pure logic (transitions, field locks, sequences) | unit, `rstest` table cases |
| Repositories | unit, a migrated SQLite file in a temp folder |
| Endpoints and WebSocket commands | `tests/integration/` through `TestApp`: happy path, errors, each guard |
| Permissions | one matrix test: every route and command against every permission |

- Tests return `anyhow::Result<()>` and use `?`. Names describe the behaviour, e.g. `readers_cannot_write`.
- Never `sleep`; use a clock trait or Tokio's paused time.
- Unit tests of `x.rs` live in `x/tests.rs`, with `x.rs` moved to `x/mod.rs`. No inline `mod tests { ... }`.
- Each test owns its temporary database, so tests run in parallel and need no service. Only S3 tests use the dev S3.

## 6. Runtime modes

| Command | Purpose |
|---|---|
| `app serve` | HTTP server, WebSocket and embedded workers. Refuses to start with pending migrations. |
| `app migrate` | applies pending migrations |
| `app config check` | validates the config, the database, the file storage and the mail server; does not call the AI |
| `app users bootstrap-admin --email <addr>` | creates the first admin; prints the link when mail is not configured |
| `app jobs list [--state <state>]`, `app jobs retry <id>` | shows and requeues background jobs |
| `app knowledge import\|reindex\|list` | manages the documents for the AI |
| `app export-ts` | writes `typescript/index.ts`; needs no config |

- `SIGTERM` stops accepting requests, closes the sockets and gives running requests and jobs `server.shutdown_grace_secs`.
- `GET /healthz` is liveness. `GET /readyz` checks the database, its migrations and the file storage.

## 7. Checklist: adding a module's first feature

1. Add the crate to `[workspace.dependencies]` and to the root `[dependencies]`.
2. Add its migration ([B09 §3](B09-sqlite.md#3-migrations)).
3. Register its services and event subscribers in `src/state`, and its routes, wire types, jobs and permissions in
   `src/modules/mod.rs`.
4. Write the unit tests and `tests/integration/<module>.rs`, registered in `main.rs`.
5. Export the TypeScript types.
6. Update the rules it builds and remove their "Not built yet" marks.
