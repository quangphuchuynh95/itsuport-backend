# B06 — Tickets and taxonomy

Details: product plan [§4](../docs/product-plan.md#4-ai-assisted-intake-and-ticket-lifecycle),
[§6](../docs/product-plan.md#6-projects-and-taxonomy) and [§8](../docs/product-plan.md#8-ticket-handling). The code is in
`crates/tickets` and `crates/taxonomy`.

## 1. Status

- The statuses are `collecting`, `open`, `in_progress`, `resolved` and `closed`. The transition table with its actors is in
  the product plan; implement it once, as one pure function that REST, the WebSocket and jobs all call.
- The backend sets the resolution outcome from the transition and the actor.
- The AI only opens a report that is `collecting` ([B07 §6](B07-ai-and-knowledge.md#6-task)). It changes no other status.

## 2. Writes

Every ticket change, whoever makes it, does all of this in one write transaction:

1. Check `revision` and increment it.
2. Apply the change.
3. Append a `ticket_activity` row with the actor, the action and the old and new values.
4. Publish the event that reaches the conversation ([B03 §5](B03-jobs-and-events.md#5-events)).

Activity is append-only.

## 3. Field ownership

A field edited by a handler is recorded in `ticket_field_locks`, and AI updates skip it. The AI may still append to
`missing_information` and `attempted_solutions`, and add a marked addendum to the description.

## 4. References

`IT-<n>` comes from a counter row incremented in the transaction that creates the ticket. Numbers are never reused.

## 5. List and board

- Everyone sees only tickets of [their projects](B10-projects.md#2-access), and employees only their own ones. `collecting` tickets are never on the board and are listed only with an explicit filter.
- Filters use indexes, text search uses FTS5, and pages use keyset cursors. The board has one cursor per column.
- The board and the list leave out archived tickets; the list shows them with `archived=true`. Only `closed` tickets can be
  archived, and leaving `closed` ends it. Reporters see their archived tickets as before.
- Moving a card calls the same transition endpoint as the detail page.

## 6. Taxonomy

- Each project has its own areas, managed with the project. Categories and priorities are shared.
- A ticket takes only areas of its project. A referenced entry can only be deactivated, never deleted.
- New tickets and edits accept only active entries; existing tickets keep inactive ones.
- The categories Problem, Requirement, Idea and Off-topic are seeded. The AI chooses by their descriptions; no code knows them.
- Categories and priorities each have exactly one active default, seeded by the migration. Submitting falls back to it. The
  default can be moved to another active entry, but not deactivated or deleted.
