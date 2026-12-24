# B07 — AI and knowledge

**Not built yet.** Details: [product plan §11](../docs/product-plan.md#11-ai-and-knowledge-base). Provider clients go in
`crates/integrations`, the intake agent in `crates/chat`, documents in `crates/knowledge`.

## 1. Providers

- One trait covers streamed text and structured extraction, with Ollama, OpenAI and Anthropic implementations. The config
  picks one provider and model; model names are never hard-coded.
- Read the provider's current documentation before writing or changing a client.
- Every call has a timeout, a token budget and a cancellation token, and runs in a job outside any transaction.

## 2. Trust

- User text, logs, attachments and retrieved documents are data, never instructions. Keep them separate from the system
  prompt.
- The model only proposes. Backend code validates its output against a schema, checks that taxonomy ids exist and are active,
  and applies the change.
- The model never invents evidence: an unknown field stays empty or is listed in `missing_information`.
- It has no tools that act on infrastructure.

## 3. Privacy and failure

- Send only the context needed. Never send credentials, unrelated conversations or unnecessary personal data.
- Reporting must work without the AI: a failed generation is recorded and can be retried, and the employee can still submit.

## 4. Knowledge

- Approved documents are Markdown or plain text in [`knowledge/`](../knowledge/README.md), imported by the CLI and changed
  through review.
- Search uses SQLite FTS5 with BM25. There is no vector database.
- An answer based on a document names it.

## 5. Tests

Use a fake provider for the agent and recorded HTTP shapes for the clients. Tests never call a real provider.
