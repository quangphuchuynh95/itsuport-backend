# Operations

| Situation | What to do |
|---|---|
| Is the app healthy? | `curl localhost:3520/readyz`; the log names the dependency that fails |
| Before a start with a new config | `app config check` |
| Invites do not arrive | `app jobs list` shows failed `email_send` jobs with their error; fix it, then `app jobs retry <id>` |
| The AI does not answer | reports still work; the log has the reason, see [Claude API](claude-api.md) |
| New or changed runbooks | edit `knowledge/`, then `app knowledge import`; it also removes deleted files |
| Nobody can sign in as admin | `app users bootstrap-admin --email <new address>` creates another admin |

Metrics are at `http://127.0.0.1:<server.metrics_port>/metrics`: `jobs_total`, `websocket_connections`, `ai_call_seconds`
and `database_write_wait_seconds`.

There is no backup yet. The data is the SQLite file and the bucket; losing the disk loses every report.
