# A02 — Errors, config and logging

## 1. Configuration

### 1.1 The config file

- The app loads the first of `--config=<path>`, `/etc/itsuport/config.toml` and `./config.toml`.
- `config.dev.example.toml` lists every key with its comment. Add each new key to it.
- Unknown keys, missing required keys and invalid values stop the process with an error that names the key.
- Users, roles and taxonomy live in the database, never in the config.

### 1.2 Overrides from the environment

- `ITSUPORT_<SECTION>__<KEY>` overrides any key: `server.port` ← `ITSUPORT_SERVER__PORT`.
- First wins: process environment, `.env` in the working directory, the config file, the defaults in code.
- Real secrets (S3, SMTP and AI keys) come only from the environment. The sample holds only the keys of the dev services.

### 1.3 Loading in code

- `itsuport_core::config` owns one typed `AppConfig`, one struct per table. Nothing else reads the environment.
- Give a component only its own table.
- Wrap secrets so that `Debug` never prints them. Validate cross-field rules at load.
- Keys are `snake_case`. Durations end in `_ms`, `_secs`, `_minutes` or `_hours`, sizes in `_bytes`.

## 2. Errors

### 2.1 Codes

`ErrorCode` in `crates/core/src/error/` is one small set of word codes for REST and the WebSocket.

| Code | HTTP | Used for |
|---|---|---|
| `invalid_payload` | 400 | malformed or invalid input |
| `unauthorized` | 401 | no valid session |
| `forbidden` | 403 | signed in without the permission |
| `not_found` | 404 | missing, or not visible to the caller |
| `method_not_allowed` | 405 | |
| `request_timeout` | 408 | |
| `conflict` | 409 | stale `revision` or a state that forbids the change |
| `idempotency_conflict` | 409 | an id reused with another payload |
| `chat_closed` | 409 | the conversation no longer accepts messages or uploads |
| `payload_too_large` | 413 | |
| `rate_limited` | 429 | |
| `temporarily_unavailable` | 503 | a dependency is down; retrying may help |
| `internal_error` | 500 | anything unexpected |

- Add a code only when a client must react differently. Codes never change meaning.
- The frontend owns the translated texts, so a new code needs a text there in every language.

### 2.2 Response body

```json
{ "errors": [{ "code": "invalid_payload", "field": "items.0.name", "message": "..." }] }
```

- `errors` has at least one entry; `field` is present only for an invalid field.
- `message` is English diagnostics. Clients never show it.
- Every failure has this body, including unknown routes, timeouts, panics and extractor rejections.

### 2.3 In code

- Handlers and services return `Result<T, AppError>`. Lower layers may have their own `thiserror` enums.
- `AppError::Internal` logs its source and never sends it.

## 3. Logging

- Use short, structured `tracing` events. Each request runs in a span with `request_id`, `method` and `path`, and
  ends with one `info` line with `status` and `latency_ms`.
- `x-request-id` is kept from the caller or created, and returned.

| Level | Used for |
|---|---|
| `error` | a `5xx`, a job that failed for good, a bug |
| `warn` | something unexpected the app recovered from |
| `info` | lifecycle, one line per request |
| `debug` | details for tracing a problem |

**Never log** passwords, tokens, keys, cookies, `Authorization` headers, message or ticket text, attachment content,
request or response bodies, or personal data beyond an id. Paths never carry a token to the backend: the invite and
reset endpoints take it in the body. The one exception is the reason in an AI provider's error, which can quote the
request: it is logged at `debug` only.
