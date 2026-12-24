# B03 — Jobs and events

Details: [product plan §10](../docs/product-plan.md#background-processing). The queue is in
`crates/core/src/jobs`, each job in its module's `jobs/`.

## 1. When to use a job

Use a job for anything that calls the network (AI, mail, S3 clean-up) or runs on a schedule. Do local work directly in
the service.

## 2. Enqueueing

Insert the job in the same write transaction as the change that causes it. If the transaction rolls back, the job is gone.

## 3. Running

- Workers run inside `app serve`. Claim one due job in a short write transaction by setting a lease owner and expiry.
- Run the job outside any transaction. Renew the lease of a long job; an expired lease makes the job claimable again.
- A job can run twice, so make it idempotent: check the current state first, and commit its result and its completion together.
- `unique_key` allows one queued or running job per subject, e.g. one AI turn per conversation.
- Retry transient failures with bounded exponential backoff and jitter. Keep exhausted and permanent failures for
  `app jobs list` and `app jobs retry <id>`.
- On shutdown stop claiming, then give running jobs the grace period.

## 4. Names and payloads

- Name jobs in snake_case as in the product plan (`ai_generation`, `email_send`).
- A payload holds ids, not content or secrets. The one-time token of an invite or reset mail is created by the job
  that sends it.

## 5. Events

- A module publishes a typed event in the write transaction of its change. Subscribers of higher modules are registered in
  `src/state/mod.rs` and run in the same transaction, so they may only write rows or enqueue jobs.
- Example: `tickets` publishes `TicketChanged`; `chat` appends the durable `ticket.updated` event to the conversation.
