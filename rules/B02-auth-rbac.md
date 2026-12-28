# B02 — Auth and RBAC

Details: product plan [§5](../docs/product-plan.md#5-rbac-and-accounts) and
[§12](../docs/product-plan.md#12-authentication-privacy-and-security). The code is in `crates/identity`; the extractors
and guards that every module uses are in `crates/core/src/auth`.

## 1. Accounts

- Accounts are local: an email and a password. They exist only by invite or `app users bootstrap-admin`.
- States are `active` and `disabled`. Only `active` users have access. An invited user has no password until the invite is
  accepted, so cannot sign in.

## 2. Credentials

- Passwords are hashed with argon2id, outside any write transaction.
- Invite and reset tokens are 256-bit random values, stored hashed, single-use and short-lived.
- Forgot-password always answers `202`. Sign-in failures never say which part was wrong.

## 3. Sessions

- Sessions are rows in SQLite. The cookie is `Secure`, `HttpOnly`, `SameSite=Lax`, with idle and absolute expiry.
- Create a new session id at sign-in. Changing a password or disabling a user revokes the sessions and closes the sockets.
- State-changing requests and WebSocket upgrades must carry an `Origin` of the allow-list (`app.public_url`,
  `app.allowed_origins`); a missing one is refused.

## 4. Permissions

- The catalog is fixed in code: each module lists its keys in `permissions.rs`. Roles are rows that reference keys.
- Each user has exactly one role. `Employee` and `Admin` are seeded.
- `Admin` is protected: it cannot be deleted or reduced, and the last active admin cannot be demoted or disabled. Check
  this inside the write transaction.
- Every request reads the session, the user state and the permissions with one query, without a cache. Sockets read them
  again on `AccessChanged` and at each heartbeat.
- Only an admin may give or change the `Admin` role, and nobody can grant a permission they lack.

## 5. Guards

- Every route and WebSocket command declares its permission. `GuardedRouter` accepts no route without a guard;
  `tests/integration/rbac.rs` checks every route and command against every permission.
- `report.*` permissions also require ownership (`reporter_id` is the caller).
- Everything that belongs to a project also needs [membership](B10-projects.md#2-access); admins see every project.
- Never trust a user id, role or permission sent by the client.

## 6. Audit

Invites, role and state changes, role edits, project and taxonomy edits write an `audit_log` row in the same
transaction, without message bodies or secrets.
