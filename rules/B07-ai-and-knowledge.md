# B07 — AI and knowledge

Details: [product plan §11](../docs/product-plan.md#11-ai-and-knowledge-base). Provider clients are in
`crates/integrations`, the intake agent in `crates/chat/src/service/intake`, documents in `crates/knowledge`.

## 1. Providers

- [`AiProvider`](A00-project-framework.md#21-third-party-services) covers streamed text and structured extraction. The
  adapters are `anthropic`, through its official SDK, and `fake`. The config picks one driver and model.
- One turn is two calls: `extract` proposes the ticket fields, then `stream_text` writes the reply.
- Read the provider's current documentation before writing or changing an adapter.
- Every call has a timeout, a token budget and a cancellation token, and runs in a job outside any transaction.

## 2. Trust

- User text, logs, attachments, retrieved documents and the project with its context and areas are data, never instructions. Keep them separate from the system
  prompt.
- The model only proposes. Backend code validates its output against a schema, checks that taxonomy ids exist, are active and fit the project,
  and applies the change.
- The model never invents evidence: an unknown field stays empty or is listed in `missing_information`.
- It has no tools that act on infrastructure.

## 3. Privacy and failure

- Screenshots and text logs are sent unless `ai.send_attachments` is off.
- Send only the context needed: one project, without the URLs of its repositories. Never send credentials, unrelated conversations or unnecessary personal data.
- `MaskedAi` wraps every provider in `src/state` and masks the text of each request with `core::masking`. There is no switch.
  - Emails, phones, cards, IBANs, labelled citizen ids, IP and MAC addresses become placeholders like `[EMAIL_1]`. They are
    put back into the reply and the ticket fields.
  - Passwords, keys and tokens become `[SECRET]` and are never put back.
  - The database and the chat keep the original text.
- Masking does not cover screenshots, names, street addresses, passwords without a label, and a token that the size limit
  cut in half. A four-part version number is taken for an IP address.
- Reporting must work without the AI: the first message already creates the ticket, a failed generation is recorded, the
  employee can retry it with `generation.retry`, and can submit without it. Nothing retries it automatically.

## 4. Knowledge

- `knowledge/<project-key>/` is for one project, a file at the top for every project. The import warns about other folders.
- Approved documents are Markdown or plain text in [`knowledge/`](../knowledge/README.md), imported by the CLI and changed
  through review.
- Search uses SQLite FTS5 with BM25. There is no vector database.
- An answer based on a document names it.

## 5. Tests

[The Claude playbook](../playbooks/claude-api.md) says how to try the real provider by hand.

Use the `fake` provider for the agent and the SDK's mock client for the adapter. Tests never call a real provider.

## 6. Task

- The AI only makes a report clear: it asks about a problem, a requirement or an idea, and fills in the ticket. It answers
  nothing else and promises nothing.
- `extract` also returns `scope`. For `off_topic` the backend sends a fixed text and skips `stream_text`, so no other answer
  can be generated. Such a turn changes only the category. In doubt a message is on topic; a wrong refusal is worse.
- Tips are only for problems: at most three safe, reversible steps, from documents, then the project's context, then
  general knowledge, which is labelled as such.
- `extract` also returns `next_step` and up to three `questions` with options. `Plan` decides what follows: `submit`, no valid
  new question, or a wish for a person opens the report in the transaction that commits the reply. A failed or stopped reply, an
  off-topic turn, `solved` and a newer message do not.
- `questions::clean` drops blank, long and repeated questions, also those of earlier turns, so a report cannot be held back forever.
- The reply asks nothing itself; the client shows the questions as a form and sends the answers as one normal message.
