# B01 — API conventions

The endpoint list is in the [product plan §9](../docs/product-plan.md#9-http-api). Only the health routes exist today.

## 1. Paths and methods

- Resources live under `/api/v1/<plural>`, admin ones under `/api/v1/admin/<plural>`, in kebab-case.
- `GET` reads, `POST` creates (`201`) or runs an action (`/tickets/{id}/status`), `PATCH` updates partially, `DELETE` deletes (`204`).
- A record the caller may not see answers `404 not_found`, so ids cannot be probed.

## 2. Bodies

- JSON with snake_case keys, UUID ids and UTC RFC 3339 timestamps.
- Unknown keys are rejected (`deny_unknown_fields`). Report every invalid field, not only the first.
- In a `PATCH`, an absent key keeps its value and `null` clears a nullable field.

## 3. Lists

**Not built yet.** Lists answer `{ "items": [...], "next_cursor": "..." | null }`. The cursor is an opaque keyset cursor
over the sort key plus `id`. Filters and sort fields are whitelisted per endpoint; an unknown one is `invalid_payload`.
Limits have a default and a maximum.

## 4. Revisions

**Not built yet.** Every ticket write carries the `revision` the client saw. A stale one answers `409 conflict` and
changes nothing ([B06 §2](B06-tickets-and-taxonomy.md#2-writes)).

## 5. Idempotency

**Not built yet.** Creating a report takes an `Idempotency-Key` header. The same key and payload returns the first result;
another payload is `idempotency_conflict`.

## 6. Limits

**Not built yet.** Sign-in, forgot-password and invite-accept are throttled per account and per client address. The client
address comes from forwarded headers only when the peer is the trusted reverse proxy.

## 7. TypeScript types

- The Rust types are the source of truth. Wire types derive `ts_rs::TS` and are registered in their module's
  `ts_types()`, called from `src/modules/mod.rs`.
- `app export-ts` writes `typescript/index.ts`. Commit it; the gate fails when it is out of date.
- The frontend copies it with `pnpm sync:backend-types`.
- Two types cannot share a name. Rename one with `#[ts(rename = "...")]`.
