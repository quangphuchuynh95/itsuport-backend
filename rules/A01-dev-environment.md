# A01 — Dev environment

## 1. Toolchain

| Tool | Source | Why |
|---|---|---|
| Rust stable | `rust-toolchain.toml` (`rustfmt`, `clippy`) | build |
| `cargo-nextest` | `cargo install --locked cargo-nextest` | test runner, `.config/nextest.toml` |
| `cargo-deny` | `cargo install --locked cargo-deny` | licenses, advisories, sources |
| Docker + Compose v2 | installed locally | dev S3 and mail; never production |
| `/usr/bin/time` | system | gate metrics |

SQLite is compiled into the binary.

## 2. Local files that are not in git

| File | Where it comes from |
|---|---|
| `config.toml` | `./setup-worktree` copies it from the main worktree or `config.dev.example.toml` |
| `.env` | optional; copy `.env.example` for environment overrides |
| `data/` | this checkout's SQLite database, created by `app migrate` |

## 3. Dev services and ports

`docker compose -f docker-compose.dev.yaml up -d --wait` starts the shared project `itsuport-dev`. Manage it from the
main worktree. The sample config uses it; `storage.driver = "local"` and `mail.driver = "log"` need no service.

| Port | Service |
|---|---|
| 3520 | `app serve` |
| 3521 | `/metrics`, when `server.metrics_port` is set |
| 5173 | the frontend's dev server |
| 55444 | S3 (`local-s3`), bucket `it-intake-attachments`, key `devkey`, secret `devsecret` |
| 55445 / 55446 | Mailpit SMTP / inbox page |

Pin exact image versions.

## 4. Worktrees

Follow the [worktree naming](../RULES.md#workflow) and run `./setup-worktree` in each new checkout. `--force`
overwrites its local files. Each checkout has its own database file, so removing the worktree leaves nothing behind.
To start over, stop the app, delete `data/` and run `app migrate`.

### 4.1 Shared Cargo target

`./setup-worktree` points every checkout at the main checkout's `target/`. A compiler wrapper keeps each checkout's own
crates apart while they share compiled dependencies.

- Run every Cargo command through [`./no-parallel`](../no-parallel), which holds one lock for all worktrees. The
  scripts take the lock themselves.
- After a forced kill, remove `.no-parallel.lock` from the main worktree once the command has stopped.
- Setup runs a full `cargo clean` when `target/` is over 50 GB.

## 5. Validation

### 5.1 Targeted checks

Run these for the changed files before each commit.

- Docs: review the Markdown and its links; `git diff --check`.
- Shell: `bash -n "$file"` and a narrow run of the changed behaviour.
- Format: `rustfmt --edition 2024 --config skip_children=true --check "$file"`.
- Size: `wc -l` and `awk 'length($0) > 120 { print FNR }'` against the [limits](A00-project-framework.md#4-naming-and-limits).
- Compile: `./no-parallel cargo check -p itsuport-<crate>`.
- Unit tests: `./no-parallel cargo nextest run -p itsuport-<crate> [<filter>]`, plus the crates above it that use the change.
- Integration tests: `./no-parallel cargo nextest run --profile integration <module>::`. They need no services and no
  confirmation when filtered.
- Wire types: `./no-parallel cargo run -- export-ts` and review the `typescript/` diff.

### 5.2 Full project scans

**Get explicit user confirmation before running any of these.** A request to run the check counts. Do not repeat a
passing scan on the same changes.

| Command | Scope |
|---|---|
| `scripts/rust-gate.sh` | format, size, Clippy, all tests, doctests, TypeScript types, dependency audit |
| `scripts/lint.sh`, `cargo clippy` | Clippy on the workspace |
| `scripts/check-size.sh`, `cargo fmt --all` | every tracked `.rs` file |
| unfiltered `cargo nextest run --profile integration` or `--profile all` | every integration test, or every test |
| `cargo deny check` | the dependency graph |

The nextest profiles are `default` and `unit` (unit tests), `integration` and `all`.

## 6. Scripts

Scripts are `bash` with `set -euo pipefail`, work from any directory and print a usage line on wrong arguments.

## 7. Lints

- The gate turns every Clippy warning into an error. A local `#[allow(clippy::...)]` needs a comment that says why.
- `unwrap` is denied outside tests; tests still prefer `?`.
- Only CLI output code prints; everything else logs through `tracing`.

## 8. Dependencies

- Pin exact versions (`=x.y.z`) and commit `Cargo.lock`. Add a dependency in the change that first uses it.
- `deny.toml` holds the allowed licenses and sources (crates.io only). A new license or exception needs a reason there.
- Vulnerable or yanked crates and unmaintained direct dependencies fail the gate; duplicate versions only warn.
