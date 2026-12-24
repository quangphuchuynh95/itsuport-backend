# B02 — Auth and RBAC

**Not built yet.** Details: product plan [§5](../docs/product-plan.md#5-rbac-and-accounts) and
[§12](../docs/product-plan.md#12-authentication-privacy-and-security). The code goes in `crates/identity`; the extractors
and guards that every module uses go in `crates/core`.

## 1. Accounts

- States are `pending`, `active` and `disabled`. Only `active` users have access.
- A first OIDC sign-in creates a `pending` user. An admin approves it with a role, or rejects it (`disabled`).
- OIDC users are keyed by `(issuer, subject)` and never linked to a local account by email.
- Local users exist only by invite.

## 2. Credentials

- Passwords are hashed with argon2id, outside any write transaction.
- Invite and reset tokens are 256-bit random values, stored hashed, single-use and short-lived.
- Forgot-password always answers `202`. Sign-in failures never say which part was wrong.
- OIDC validates issuer, audience, nonce, state and PKCE.

## 3. Sessions

- Sessions are rows in SQLite. The cookie is `Secure`, `HttpOnly`, `SameSite=Lax`, with idle and absolute expiry.
- Create a new session id at sign-in. Changing a password or disabling a user revokes the sessions and closes the sockets.
- State-changing requests need CSRF protection; WebSocket upgrades check the Origin allow-list.

## 4. Permissions

- The catalog is fixed in code: each module lists its keys in `permissions.rs`. Roles are rows that reference keys.
- Each user has exactly one role. `Employee` and `Admin` are seeded.
- `Admin` is protected: it cannot be deleted or reduced, and the last active admin cannot be demoted or disabled. Check
  this inside the write transaction.
- Resolve permissions from the database, through a short cache that role and user changes invalidate.

## 5. Guards

- Every route and WebSocket command declares its permission. A route without a guard is on an explicit public list that a
  test checks.
- `report.*` permissions also require ownership (`reporter_id` is the caller).
- Never trust a user id, role or permission sent by the client.

## 6. Audit

Approvals, invites, role and state changes, role edits and taxonomy edits write an `audit_log` row in the same
transaction, without message bodies or secrets.
