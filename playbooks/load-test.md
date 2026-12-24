# Load test

```sh
./no-parallel cargo nextest run --release --profile integration --run-ignored only --no-capture
```

100 employees hold a socket and send 5 messages each, one after the other, while a handler reloads the board. The AI is the
fake one, so this measures the app and SQLite, not the provider.

| Measured 2026-12-24, release build, Xeon E-2286M (16 threads), local disk | |
|---|---|
| Answered messages | 463 per second |
| `ack` of a message | p50 1.5 ms, p95 7.5 ms, max 24 ms |
| Board | p95 3 ms |

Safe target from this: 100 open chats and 50 messages per second, about a tenth of the measured rate. Measure again on the
production host.

A real AI turn takes seconds, not milliseconds. `jobs.concurrency` limits the turns that run at once, so raise it when
employees wait for the AI while the server is idle, and stay within the provider's rate limit.
