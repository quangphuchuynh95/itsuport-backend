# B09 — SQLite

`itsuport_core::db::Db` owns the database. Nothing else opens it.

## 1. Connections

- `Db::reader()` is a pool whose connections cannot write (`query_only`). `Db::begin_write()` starts a transaction on the
  single write connection.
- Every connection uses WAL, `foreign_keys=ON`, `synchronous=NORMAL` and the configured `busy_timeout`.
- Exactly one app process opens the file, on a local disk.

## 2. Transactions

- Write only through `begin_write()`, which uses `BEGIN IMMEDIATE`. Everything a change needs is in one transaction.
- **Never await the network, a password hash or a user inside a write transaction:** it blocks every other write.
- Do not call `begin_write()` while holding one; the single connection would wait for itself. Pass the transaction down.
- Read inside the transaction what the write depends on (`revision`, the last admin, a counter).

## 3. Migrations

- Files are `crates/migration/migrations/<yyyymmddhhmmss>_<description>.sql`, embedded in the binary and forward-only.
- Never edit a migration that is on `main`: its checksum is stored, and `app migrate` refuses a changed file.
- Keep them backward compatible with the running release: add first, remove in a later release.
- SQLite cannot alter most constraints. Rebuild the table by its documented procedure and check foreign keys afterwards.

## 4. Schema

- Tables are plural `snake_case` and `STRICT`. Ids are UUID v7 text, timestamps UTC RFC 3339 text in one fixed-width format,
  so that they sort.
- Declare foreign keys, unique constraints and `CHECK`s for enum columns, and index every foreign key and list filter.
- FTS5 tables are kept in sync by triggers in the same migration.

## 5. Queries

- Bind every value. Build dynamic SQL with `QueryBuilder` and only from whitelisted names.
- SQL lives in `repository/`. Queries are checked by repository tests on a real file, not by sqlx's compile-time macros,
  so a build needs no database.
