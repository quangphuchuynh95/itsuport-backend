# B05 — WebSocket protocol

The commands, events and examples are in the
[product plan §7](../docs/product-plan.md#7-websocket-application-protocol). The code is in `crates/chat`.

## 1. Contract

- `GET /ws/v1/conversations/{id}`, subprotocol `helpdesk.v1`, JSON text frames. It carries only the intake conversation;
  handlers use REST.
- Rust types define the envelope, commands and events, and are [exported to TypeScript](B01-api-conventions.md#7-typescript-types).
- Additive changes keep v1. A breaking change needs a new subprotocol.
- Reject unknown command fields. Errors use the shared [codes](A02-errors-config-logging.md#21-codes).

## 2. Access

Check at upgrade: Origin, session, active user, `report.view_own` and ownership of the conversation. Close the socket when
the session ends. Every command declares its own permission.

## 3. Durable events

- Allocate `seq` from `conversations.latest_seq` in the write transaction that stores the change, the event, the command
  receipt and any job. `(conversation_id, seq)` is unique.
- Wake the sockets only after the commit. An `ack` means committed, not that the AI has finished.
- The `questions` of an assistant message are only in `message.created` and the snapshot, not in deltas.
- `message.delta` is transient and has no `seq`. The committed `message.created` replaces it.

## 4. Commands

- Every mutation has a client UUID. The same id and payload returns the first result; another payload is `idempotency_conflict`.
- `ticket.*` commands carry `revision`.

## 5. Replay

The hub only wakes sockets. A woken socket reads the committed events after the last `seq` it sent from the database, so none
is missing, repeated or out of order. On `session.resume` it does the same from `last_seq`, then sends `session.ready`. Only
deltas travel through the hub.

## 6. Limits

Bound the frame size, sockets per user, input rate and outbound queue. Disconnect a slow client instead of buffering without
limit; it can resume. Only one AI generation runs per conversation.

## 7. Chat closing

- A chat closes `chat.close_after_days` (30) after its last message. It stays readable.
- `message.send` and uploads then fail with `chat_closed`. The backend decides from the clock on every write; `closes_at` in
  the snapshot is only for display.
- `ticket.resolve` and `ticket.reopen` still work. Reopening a ticket does not reopen its chat.
