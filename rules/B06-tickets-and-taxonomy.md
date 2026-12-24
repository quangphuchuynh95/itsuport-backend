# B06 — Tickets and taxonomy

**Not built yet.** Details: product plan [§4](../docs/product-plan.md#4-ai-assisted-intake-and-ticket-lifecycle),
[§6](../docs/product-plan.md#6-taxonomy) and [§8](../docs/product-plan.md#8-ticket-handling). The code goes in
`crates/tickets` and `crates/taxonomy`.

## 1. Status

- The statuses are `collecting`, `open`, `in_progress`, `resolved` and `closed`. The transition table with its actors is in
  the product plan; implement it once, as one pure function that REST, the WebSocket and jobs all call.
- The backend sets the resolution outcome from the transition and the actor.
- The AI never changes a status.

## 2. Writes

Every ticket change, whoever makes it, does all of this in one write transaction:

1. Check `revision` and increment it.
2. Apply the change.
3. Append a `ticket_activity` row with the actor, the action and the old and new values.
4. Publish the event that reaches the conversation ([B03 §5](B03-jobs-and-events.md#5-events)).

Activity is append-only.

## 3. Field ownership

A field edited by a handler is recorded in `ticket_field_locks`, and AI updates skip it. The AI may still append to
`missing_information`, `attempted_solutions` and `reproduction_steps`, and add a marked addendum to the description.

## 4. References

`IT-<n>` comes from a counter row incremented in the transaction that creates the ticket. Numbers are never reused.

## 5. List and board

- Employees see only their own tickets. `collecting` tickets are never on the board and are listed only with an explicit filter.
- Filters use indexes, text search uses FTS5, and pages use keyset cursors. The board has one cursor per column.
- Moving a card calls the same transition endpoint as the detail page.

## 6. Taxonomy

- Areas, categories and priorities are managed by admins. A referenced entry can only be deactivated, never deleted.
- New tickets and edits accept only active entries; existing tickets keep inactive ones.
- Categories and priorities each have exactly one active default, seeded by the migration. Submitting falls back to it. The
  default can be moved to another active entry, but not deactivated or deleted.
