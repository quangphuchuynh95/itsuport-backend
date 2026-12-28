# Internal IT Issue Intake & Handling — Production Plan

**Version:** 3.1<br>
**Delivery:** One complete production-ready release  
**Scope:** An internal system for reporting and handling issues. It is the system of record, not a customer-support platform.

## 1. Product definition

Build a self-hosted application with three audiences:

- **Employees** pick a project and describe a problem, a requirement or an idea in a chat-based web interface. An AI agent only clarifies: it asks targeted questions, may suggest tips for a problem, and produces a structured ticket.
- **Handlers** triage and work those tickets in the same application, using a list view and a kanban board.
- **Admins** manage users, roles, permissions, projects, and the ticket taxonomy. People with `project.manage` look after their own projects: context, repositories, areas, and members.

Tickets, conversations, and handling history are stored in the application's own database. No external task-management system is involved.

### Goals

- Make reporting technical problems easy for employees.
- Collect reproducible, actionable technical information without requiring employees to understand ticket formats.
- Identify the affected area, category, impact, priority, environment, and attempted workarounds.
- Suggest safe troubleshooting steps when relevant.
- Refuse everything that is not a problem, a requirement or an idea for a project.
- Give handlers a list view and a kanban board to triage, correct, and progress tickets.
- Control every capability through role-based access control (RBAC) that admins manage.
- Let employees track their own reports, add information, mark them resolved, and reopen them.
- Keep deployment, maintenance, and configuration simple.

### Explicitly out of scope for this release

- An AI that reads the code of a project's repositories ([T0001](../backlogs/T0001-ai-reads-repositories.md)), and moving a ticket to another project.
- Integrations with external ticket systems such as Google Sheets, Lark Base, or Jira, including sync jobs.
- Handler-to-employee messaging, AI follow-ups after intake, and status-change notifications to employees.
- Single sign-on (OIDC) and self-registration. Accounts are local and invite-only.
- Email notifications other than account invitations and password resets.
- Ticket assignment, teams, queues, SLAs, sprint management, and live (push) board updates.
- Database backup and restore automation. This is deferred; see §13.
- External customer support, customer accounts, and CRM.
- Automated production changes, shell execution, account resets, or access to arbitrary infrastructure.
- SSR, Next.js, microservices, Kubernetes, Redis, separate message brokers, a separate vector database, and PostgreSQL.
- Multi-tenant SaaS and billing.

There is exactly **one SPA**. It shows employee, handler, and admin screens according to the signed-in user's permissions.

## 2. Architecture and technology choices

| Layer | Technology |
| --- | --- |
| Frontend | Vite, React, TypeScript, Ant Design, Emotion, TanStack Router and Query; UI in English and Vietnamese (French later) |
| Rendering | Client-side SPA (CSR only) |
| Backend | Rust, Axum, Tokio |
| Persistence | SQLite (WAL mode), SQLx, SQL migrations |
| REST | JSON resources and HTTP file uploads |
| Realtime | Native WebSocket with a versioned JSON application protocol (intake conversation) |
| Background jobs | SQLite-backed leased jobs inside the Axum process |
| Knowledge retrieval | SQLite FTS5 over approved documentation |
| Attachments | Any S3-compatible object store (private bucket), proxied through the app |
| Email | SMTP (for example, the `lettre` crate), used for invites and password resets only |
| Reverse proxy and SPA serving | Caddy |
| Deployment | systemd service for the backend; Docker Compose for development services only |
| AI integration | Provider abstraction; the first adapter is the Anthropic API (Claude) |
| Third-party services | Always behind [our own abstraction](../rules/A00-project-framework.md#21-third-party-services), except SQLite |

> The architecture is a modular monolith. A single Rust application contains the HTTP API, the WebSocket service, the agent, RBAC, ticket handling, and the embedded background workers. A single SPA contains all screens.

```mermaid
flowchart TD
    Employee["Employee"] --> Portal["Portal · Vite SPA"]
    Handler["Handler"] --> Portal
    Admin["Admin"] --> Portal
    Portal <-->|HTTPS / WSS| Caddy["Caddy"]
    Caddy -->|Static files| Assets["Compiled SPA"]
    Caddy <-->|REST / WebSocket| Axum["Rust / Axum modular monolith"]
    Axum <--> DB[("SQLite · WAL")]
    Axum <-->|Private objects| S3["S3-compatible storage"]
    Axum -->|Invites / resets| SMTP["SMTP server"]
    Axum <-->|AI inference| AI["Configured AI provider"]
```

In production, Caddy serves the compiled SPA, terminates HTTPS and proxies to the backend, which runs as a single systemd service. Docker is used only for development services. The S3-compatible store and the SMTP server are external services set in configuration.

### SQLite operating constraints

- **Single instance.** Exactly one `app` process may open the database. Horizontal scaling and multiple replicas are not supported.
- Enable `journal_mode=WAL`, `foreign_keys=ON`, `synchronous=NORMAL`, and a `busy_timeout`.
- Serialize writes. Use a dedicated write connection (pool size 1), or open every write transaction with `BEGIN IMMEDIATE`. Reads use a separate pool.
- Keep write transactions short. Never hold a transaction across a network call (AI, S3, or SMTP).
- The database file must sit on a local disk, not a network filesystem.

## 3. Portal and roles in the UI

The SPA shows routes according to the user's permissions (§5). Hiding a route is only a convenience. The backend enforces every permission.

| Route | Required permission | Purpose |
| --- | --- | --- |
| `/login` | — | Email and password sign-in |
| `/forgot-password` | — | Request a password reset email |
| `/invite/:token` | — | Accept an invite and set a password |
| `/reset/:token` | — | Reset a password |
| `/` | `report.create` | Start a new report (project, optional area pick, then chat) |
| `/reports` | `report.view_own` | List the employee's own reports |
| `/reports/:id` | `report.view_own` | Report, conversation, evidence, status; add info, resolve, reopen |
| `/tickets` | `ticket.view_all` | List view: filter, search, sort, paginate |
| `/tickets/board` | `ticket.view_all` | Kanban board by status |
| `/tickets/:id` | `ticket.view_all` | Handler detail: conversation, attachments, editable fields, status, activity |
| `/admin/users` | `user.view` | Users, invites, role, disable |
| `/admin/roles` | `role.manage` | Roles and permission matrix |
| `/admin/projects` | `project.manage` | Projects of the user; admins see all and create them |
| `/admin/projects/:id` | `project.manage` | General, context, repositories, areas, members |
| `/admin/categories` | `taxonomy.manage` | Manage categories |
| `/admin/priorities` | `taxonomy.manage` | Manage priorities |

### Employee experience

The employee can:

- Pick one of their **projects**; the first one is preset.
- Optionally pick the affected **Area** (for example Customer Web, Mini app, or Admin panel) before describing the problem. If they skip it, the AI infers the area.
- Describe the problem, requirement or idea in natural language.
- Attach screenshots and relevant logs.
- Answer the AI's questions by choosing options or writing an own answer. Every question can be skipped.
- Confirm whether a recommended workaround helped.
- Review the AI-generated issue summary, and submit it at any time. A report that is clear goes to the team by itself.
- After submission, **add more information through the AI chat**. The AI updates the ticket details, and the status does not change.
- **Mark the ticket resolved** when the problem is gone.
- **Reopen** a ticket in `resolved`, which returns it to `open`.

The AI must not require a long form before accepting an issue. An interrupted conversation stays saved and resumable. A chat closes 30 days (configurable) after its last message: it stays readable and refuses new messages and uploads, while the employee can still resolve or reopen the ticket and start a new report. If a user abandons a substantive report that is still collecting, a configurable inactivity deadline submits it as `open`, with missing information clearly marked, so it is never silently dropped.

Language selection is automatic where feasible. Chat uses the employee's language, and the structured ticket uses the organization's configured ticket language.

### Handler experience

- **List view** (`/tickets`) filters by status, project, area, category, priority, reporter, and created date range. It has full-text search on title and description, sortable columns, and cursor pagination.
- **Kanban board** (`/tickets/board`) has fixed columns `open`, `in_progress`, `resolved`, `closed`. Dragging a card changes the status (`ticket.change_status`), and the board can be filtered by project, area, category, and priority. Each column loads a limited page with "load more". The board loads over REST and refreshes on navigation or when the user refreshes; there are no live push updates.
- **Ticket detail** (`/tickets/:id`) shows the full intake conversation (read-only) and attachments. It allows editing title, description, area, category, priority, impact, environment, and error details (`ticket.edit_fields`). It also has status controls and the **activity history** (`ticket.view_activity`).
- **Archiving** (`ticket.change_status`) takes a closed ticket off the board and the list. It is possible per ticket, or for the whole closed column with its filters. A filter of the list shows archived tickets, which can be restored. Reporters notice nothing.
- Every handler write carries the ticket `revision`. A stale revision returns `409 conflict`, and the UI asks the handler to reload.
- Handlers do not message employees in this release.

### Admin experience

- **Users:** list and search users. Invite users by email. Change a user's role. Disable or re-enable users. Resend invites.
- **Roles:** create, rename, and delete roles. Toggle permissions in a matrix. The protected `Admin` role cannot be deleted or stripped of permissions, and the system refuses any change that would leave no active Admin.
- **Taxonomy:** create, edit, reorder, and deactivate categories and priorities (§6).
- **Projects:** create, order, deactivate; edit the context, repositories, areas, and members (§6).

## 4. AI-assisted intake and ticket lifecycle

### Workflow

1. Persist the employee's first substantive message (with their project and optional area pick), and create a local ticket in `collecting`.
2. Determine the likely area (unless the employee picked one), category, impact, and priority from the **active** taxonomy entries.
3. Ask focused follow-up questions only when information is missing. Up to three questions come as one form with likely answers to choose from and room for an own answer. If the area is ambiguous, offer the active areas as options. Never repeat a question, and never hold a report back for details that are only nice to have.
4. Retrieve relevant approved knowledge-base passages when useful.
5. For a problem, suggest at most three safe, reversible steps from documents, the project's context or, labelled as such, general knowledge. Do not invent policies or execute infrastructure actions. Skip troubleshooting when the employee asks for immediate human help or the priority is marked `is_urgent`.
   Something that is not a report gets a fixed refusal and no other answer. The ticket stays, in the category Off-topic.
6. Generate and validate the structured ticket.
7. Record whether the employee confirms a workaround or needs the technical team.
8. When the team could start, no new question is left or the employee asks for a person, move the ticket to `open` together with the reply. The same happens on confirmation and when the idle deadline passes. If a workaround was confirmed, move it to `resolved` with outcome `workaround_confirmed`.
9. Show the reference (for example `IT-1042`) immediately.
10. After submission, additional employee messages trigger an AI **details update**. The AI may append to or refine descriptive fields and `missing_information`. This bumps `revision` and writes an activity entry, but never changes status. The AI never overwrites a field that a handler has edited (see §8).

### Statuses

`collecting` → `open` → `in_progress` → `resolved` → `closed`

| From | To | Allowed actor |
| --- | --- | --- |
| `collecting` | `open` | Reporter (`ticket.confirm`), AI (the report is clear), idle-timeout job |
| `collecting` | `resolved` | Reporter confirms an AI workaround |
| `open` | `in_progress` | Handler (`ticket.change_status`) |
| `open`, `in_progress` | `resolved` | Handler (`ticket.change_status`); reporter (`ticket.resolve`) |
| `in_progress` | `open` | Handler (`ticket.change_status`) |
| `resolved` | `open` | Reporter (`ticket.reopen`); handler (`ticket.change_status`) |
| `resolved` | `closed` | Handler (`ticket.change_status`) |
| `closed` | `open` | Handler (`ticket.change_status`) |

`collecting` tickets do not appear on the kanban board. Handlers can see them in the list view with an explicit status filter. Employees cannot reopen `closed` tickets.

Archived is a mark on a `closed` ticket (`archived_at`), not a status. Leaving `closed` removes it. Nothing is deleted.

Resolution outcome: `unknown`, `workaround_confirmed`, `requires_team`, `resolved_by_reporter`, `resolved_by_team`. The backend sets the outcome from the transition and actor. Reopening resets it to `requires_team`.

Every substantive issue is recorded. A request for immediate human help or a high-impact incident must not be delayed by unnecessary troubleshooting.

Use one ticket per conversation. If the employee raises several distinct issues, ask them to create a separate report. Confirmation is not required: a clear report opens by itself, and the idle deadline submits the others.

### Ticket contract

```typescript
interface Ticket {
  id: string;
  reference: string;            // e.g. "IT-1042", server-generated
  conversation_id: string;
  project_id: string;           // never changes
  reporter_id: string;
  title: string;
  description: string;
  area_id: string | null;       // admin-defined Area
  category_id: string | null;   // admin-defined Category
  priority_id: string | null;   // admin-defined Priority
  impact: string;
  environment: string | null;
  error_details: string | null;
  attempted_solutions: string[];
  missing_information: string[];
  attachment_ids: string[];
  status: "collecting" | "open" | "in_progress" | "resolved" | "closed";
  resolution_outcome: "unknown" | "workaround_confirmed" | "requires_team" |
                      "resolved_by_reporter" | "resolved_by_team";
  revision: number;             // optimistic concurrency, +1 on every change
  created_at: string;
  updated_at: string;
}
```

Use stable IDs, UTC timestamps, and a human-readable reference generated by the server from a monotonic counter. Unknown fields stay null or empty, or are explicitly listed as missing. The model must never invent diagnostic evidence. `area_id`, `category_id`, and `priority_id` may be null while collecting. On submission, `category_id` and `priority_id` fall back to configured defaults when the AI cannot determine them, and `area_id` may stay null.

AI classification is advisory. The backend validates taxonomy IDs (they must exist, be active and fit the project), state transitions, and output schemas. Handlers make the final classification decisions.

## 5. RBAC and accounts

### Model

- **Permissions** are a fixed catalog defined in code. Roles reference them by key.
- **Roles** are stored in the database and managed by admins. Each role is a named set of permissions.
- Each user has **exactly one role**.
- Seeded roles:
  - **Employee:** `report.create`, `report.view_own`. Editable and deletable, but it is the default role suggested when inviting a user.
  - **Admin:** every permission. **Protected:** it cannot be deleted, and its permissions cannot be reduced. The last active Admin user cannot be demoted or disabled.

| Permission | Grants |
| --- | --- |
| `report.create` | Start reports, chat with the AI, upload attachments to own conversations |
| `report.view_own` | View own reports; add info, resolve, reopen own tickets |
| `ticket.view_all` | View every ticket of the user's projects, its conversation and attachments; list and board |
| `ticket.edit_fields` | Edit ticket fields |
| `ticket.change_status` | Change ticket status (board drag, detail controls) |
| `ticket.view_activity` | View ticket activity history |
| `user.view` | View users |
| `user.invite` | Invite users by email; resend invites |
| `user.manage` | Change a user's role; disable or enable users; trigger password reset |
| `role.manage` | Create, edit, and delete roles and their permissions |
| `project.manage` | Edit the user's own projects: texts, repositories, areas, members |
| `taxonomy.manage` | Manage categories and priorities |

### Enforcement

- Every HTTP route and WebSocket command declares the permission it requires. Ownership checks apply on top of that: `report.view_own` covers only tickets whose `reporter_id` is the caller. Everything in a project also requires membership; only the protected Admin role sees every project (§6).
- Permissions are resolved from the database on each request. A role change takes effect on the user's next request. Disabling a user revokes all of their sessions and closes their WebSockets.
- Never trust client-supplied user IDs, role IDs, or permission claims.
- Admin actions (invite, role change, disable, role edit, project edit, taxonomy edit) are written to an audit log.

### Account lifecycle

- An admin invites a user by email with a role. The user sets a password through the invite link and can then sign in.
- States: `active`, `disabled`.
- Invite and reset emails are in English.
- Invite and password-reset tokens are random, stored hashed, single-use, and expire after a configurable time.
- First admin: `app users bootstrap-admin --email <addr>` creates an active Admin-role local user and sends an invite. If SMTP is not configured, it prints the one-time link to stdout.

## 6. Projects and taxonomy

A **project** groups reports, people and knowledge.

| Part | Notes |
| --- | --- |
| Name, description | Shown when an employee picks a project |
| Key | `a-z`, `0-9`, `-`; names the folder `knowledge/<key>/`; never changes |
| Context | Markdown, at most 20,000 characters; the AI reads it in every turn. No secrets: it goes to the AI provider |
| Repositories | Name, URL and description. The AI gets no URL and does not read code |
| Areas | See below |
| Members | Users who report or handle in this project |

- Users see only their projects. Removing a member takes away access at once, also to their own reports. The protected Admin role sees every project.
- `project.manage` edits the user's own projects. Only admins create, order, deactivate and delete projects. A project with reports can only be deactivated.
- Employees see their projects in the admins' order; the first active one is preset.

There are three lists: **Areas** of each project (the affected product or system, such as Customer Web, Mini app, or Admin panel), **Categories** (the kind of report) and **Priorities**, which all projects share.

| Field | Areas | Categories | Priorities |
| --- | --- | --- | --- |
| `name` | ✓ | ✓ | ✓ |
| `description` (also given to the AI as a hint) | ✓ | ✓ | ✓ |
| `sort_order` | ✓ | ✓ | ✓ |
| `active` | ✓ | ✓ | ✓ |
| `rank` (higher means more severe) | — | — | ✓ |
| `is_urgent` (skip troubleshooting, highlight in UI) | — | — | ✓ |
| `is_default` (fallback on submission) | — | ✓ | ✓ |

- An entry that tickets reference cannot be deleted, only deactivated. Inactive entries stay on existing tickets but cannot be chosen for new tickets or edits.
- The AI receives only active entries (name and description) and must answer with their IDs. The backend rejects unknown or inactive IDs.
- Areas start empty. The initial migration seeds the category "General" and the priority "Normal" as defaults, and the categories Problem, Requirement, Idea and Off-topic, so employees can report from the first day. Admins can rename them.
- There is always exactly one active default category and one active default priority. The default can be moved to another entry, but not deactivated or deleted.

## 7. WebSocket application protocol

The WebSocket carries the **intake conversation** between an employee and the AI. Handler actions use REST. The WebSocket transport is not the chat protocol: the application layer above it is explicit and versioned, and shared by frontend and backend.

### 7.1 Transport and authentication

- Endpoint: `GET /ws/v1/conversations/{conversation_id}`
- WebSocket subprotocol: `helpdesk.v1`
- Encoding: UTF-8 JSON text frames, no binary file uploads.
- Authentication: the same-origin secure session cookie, validated at upgrade and throughout the session.
- Authorization: the caller must be `active`, hold `report.view_own`, and own the conversation. Never trust a client-provided user ID.
- Reject unsupported subprotocol versions and untrusted origins.
- Use native WebSocket ping/pong, starting with a 30-second heartbeat and a configurable idle timeout.
- Limit frame sizes, connections per user, input rates, and outbound queues. Disconnect slow clients with an appropriate close code; they can resume.

### 7.2 Envelope

Conceptual TypeScript representation:

```typescript
interface Envelope<T> {
  v: 1;
  type: string;
  id?: string;       // Client mutation command UUID
  reply_to?: string; // Correlates an ack/error with a client command
  seq?: number;      // Durable event sequence, per conversation
  data: T;
}
```

Rust serde types and the schemas generated from them are the source of truth. Generate TypeScript discriminated unions from them and verify the generated contract in CI. The sequence is a JSON integer within JavaScript's safe-integer range that increases monotonically per conversation. Only committed durable events receive a sequence number.

### 7.3 Client commands

| Command | Required payload | Semantics |
| --- | --- | --- |
| `session.resume` | `last_seq` | First command on each connection; 0 starts replay |
| `message.send` | `text`, `attachment_ids[]` | Persist the employee message and queue AI processing (intake, or a details update after submission) |
| `generation.cancel` | `generation_id` | Request cancellation of the active generation |
| `generation.retry` | none | Let the AI answer again after a failed or cancelled generation |
| `ticket.confirm` | `ticket_id`, `revision` | Confirm the generated summary; `collecting` → `open` |
| `ticket.resolve` | `ticket_id`, `revision` | Reporter marks the issue resolved |
| `ticket.reopen` | `ticket_id`, `revision` | Reporter reopens a `resolved` ticket; → `open` |

All mutation commands require a unique `id`. A retry of an unacknowledged command reuses the same ID. Idempotency is scoped to the employee and conversation, and reusing an ID with a different payload is rejected. A stale `revision` returns `conflict`.

### 7.4 Server events

| Event | Durable | Payload / purpose |
| --- | --- | --- |
| `session.ready` | No | Conversation ID and latest replayed sequence; live session is ready |
| `session.reset_required` | No | Historical cursor unavailable; fetch the current snapshot with its sequence and reconnect |
| `ack` | No | Command accepted, correlated by `reply_to`, with the committed sequence where applicable |
| `message.created` | Yes | Full committed employee or assistant message, role, message ID, timestamp, and the `questions` of an assistant message (`text`, `options[]`, `multiple`) if it has any |
| `generation.started` | Yes | Generation ID, target assistant message ID |
| `message.delta` | No | Generation ID, message ID, chunk index, streamed text |
| `generation.failed` | Yes | Generation ID and safe failure code |
| `generation.cancelled` | Yes | Generation ID and final cancellation state |
| `ticket.created` | Yes | Ticket ID, reference, revision, status |
| `ticket.updated` | Yes | Ticket ID, revision, status, changed-field summary (from the AI, the reporter, or a handler) |
| `error` | No | Error code, safe message, retryable flag, optional `reply_to` |

Handler edits and status changes also append a durable `ticket.updated` event to the ticket's conversation stream. This keeps the reporter's report view consistent on reload and replay. It is not a notification feature.

The server rejects extra fields in client commands. The server generates database IDs and timestamps, and clients never supply durable events.

### 7.5 Example exchange

Employee sends a message:

```json
{
  "v": 1,
  "type": "message.send",
  "id": "3c0ec056-7f87-4e5c-9413-007bb61b155c",
  "data": {
    "text": "VPN disconnects every few minutes.",
    "attachment_ids": []
  }
}
```

The server acknowledges only after committing the message, the event, and the AI job in one transaction:

```json
{
  "v": 1,
  "type": "ack",
  "reply_to": "3c0ec056-7f87-4e5c-9413-007bb61b155c",
  "data": {
    "accepted": true,
    "committed_seq": 12
  }
}
```

The committed event is broadcast to every authorized connection for that conversation:

```json
{
  "v": 1,
  "type": "message.created",
  "seq": 12,
  "data": {
    "message_id": "msg-001",
    "role": "employee",
    "text": "VPN disconnects every few minutes.",
    "created_at": "2026-12-24T04:00:00Z"
  }
}
```

After a durable `generation.started` event at sequence 13, the AI streams ephemeral text:

```json
{
  "v": 1,
  "type": "message.delta",
  "data": {
    "generation_id": "gen-002",
    "message_id": "msg-002",
    "index": 0,
    "text": "Which operating system"
  }
}
```

The final response is committed as the authoritative message:

```json
{
  "v": 1,
  "type": "message.created",
  "seq": 14,
  "data": {
    "message_id": "msg-002",
    "generation_id": "gen-002",
    "role": "assistant",
    "text": "Which operating system are you using?",
    "created_at": "2026-12-24T04:00:02Z"
  }
}
```

On reconnect:

```json
{
  "v": 1,
  "type": "session.resume",
  "data": {
    "last_seq": 12
  }
}
```

The server replays events 13 and 14 in order, then sends `session.ready` with `latest_seq: 14` before any further live events.

### 7.6 Reliability and ordering

- Persist the conversation message, event sequence, command receipt, and any matching durable job atomically, in one `BEGIN IMMEDIATE` transaction.
- Allocate sequences inside that write transaction from `conversations.latest_seq`. Enforce a unique constraint on `(conversation_id, seq)`.
- An acknowledgement confirms command receipt, not AI completion.
- Clients apply each durable event exactly once, by sequence. They ignore duplicates and reconnect when they detect a gap.
- Subscribe and buffer live events before establishing the replay boundary. Replay up to a captured committed high-water mark, then drain newer buffered events in order without a gap.
- Clients store their cursor for reconnects and use exponential backoff with jitter. They fetch a current snapshot when the server requires a reset.
- Streaming deltas are transient and indexed within a generation. If the client disconnects mid-generation, it replays state and shows the agent as working until a terminal event arrives; it does not reconstruct lost deltas. The final committed message replaces the transient stream.
- Only one AI generation may be active per conversation. Queue or coalesce follow-up messages in order. Cancellation and recovery must commit a terminal state.
- Standard error codes: `invalid_payload`, `unauthorized`, `forbidden`, `conflict`, `rate_limited`, `idempotency_conflict`, `chat_closed`, `temporarily_unavailable`, `internal_error`. Never expose secrets or provider internals.
- Additive changes keep protocol v1 compatible. Breaking changes require a newly negotiated subprotocol.

## 8. Ticket handling

- The application database is the only source of truth for tickets, conversations, and handling history.
- **Optimistic concurrency:** every ticket mutation, whether from a handler, the reporter, the AI, or a job, checks and increments `revision` in the same write transaction. A handler request with a stale revision returns `409`.
- **Field ownership:** once a handler edits a field, `ticket_field_locks` records it as handler-owned. Later AI details updates must not overwrite handler-owned fields. The AI may still append to `missing_information` and `attempted_solutions`, and may add new facts to the description as a clearly marked addendum.
- **Activity history:** every change writes a `ticket_activity` row with the actor (user, AI, or system job), the action, the changed fields with old and new values, and a timestamp. Examples: created, submitted, status changed, field edited, AI details update, attachment added, reopened. Activity is append-only.
- **List queries** use indexed filters (status, area, category, priority, reporter, created_at) and FTS5 over title and description. Pagination uses keyset cursors.
- **Board queries** return per-status columns with a page size limit and a cursor per column.
- Changing status from the board calls the same transition endpoint as the detail page and follows the transition table in §4.

## 9. HTTP API

REST handles authentication, initial page data, handler and admin operations, and attachment transfers. WebSockets carry live intake conversations.

### Authentication and session

| Method | Endpoint | Purpose |
| --- | --- | --- |
| GET | `/api/v1/me` | Current user, role, and effective permissions |
| POST | `/api/v1/auth/local/login` | Email/password sign-in |
| POST | `/api/v1/auth/invite/accept` | Accept an invite token and set a password |
| POST | `/api/v1/auth/password/forgot` | Request a reset email (always returns 202) |
| POST | `/api/v1/auth/password/reset` | Reset a password with a token |
| POST | `/api/v1/auth/logout` | End the session |

### Employee reports

| Method | Endpoint | Purpose |
| --- | --- | --- |
| POST | `/api/v1/conversations` | Create a report conversation (`project_id`, optional `area_id`, idempotency key) |
| GET | `/api/v1/conversations` | Paginated list of own reports |
| GET | `/api/v1/conversations/{id}` | Current snapshot and event cursor |
| GET | `/api/v1/conversations/{id}/messages` | Paginated message history |
| POST | `/api/v1/attachments` | Upload an attachment scoped to an owned conversation |
| GET | `/api/v1/attachments/{id}` | Authorized download (owner, or `ticket.view_all`) |

### Tickets (handlers; reporters see their own tickets read-only)

| Method | Endpoint | Purpose |
| --- | --- | --- |
| GET | `/api/v1/tickets` | List with filters, search, sort, cursor |
| GET | `/api/v1/tickets/board` | Kanban columns by status with per-column cursors |
| GET | `/api/v1/tickets/{id}` | Ticket detail |
| PATCH | `/api/v1/tickets/{id}` | Edit fields; body includes `revision` |
| POST | `/api/v1/tickets/{id}/status` | Transition status; body includes `to` and `revision` |
| POST | `/api/v1/tickets/{id}/archive` | Archive or restore a closed ticket; body includes `archived` and `revision` |
| POST | `/api/v1/tickets/board/archive` | Archive all closed tickets that match the filters of the board; returns their number |
| GET | `/api/v1/tickets/{id}/activity` | Activity history |
| GET | `/api/v1/tickets/{id}/conversation` | Read-only intake conversation for handlers |

### Projects and taxonomy (read)

| Method | Endpoint | Purpose |
| --- | --- | --- |
| GET | `/api/v1/projects` | Own projects, without the context |
| GET | `/api/v1/areas?project_id=` | Active areas of a project |
| GET | `/api/v1/categories`, `/api/v1/priorities` | Active entries for pickers and filters |

### Admin

| Method | Endpoint | Purpose |
| --- | --- | --- |
| GET | `/api/v1/admin/users` | List and search users (filter by state, role) |
| POST | `/api/v1/admin/users/invite` | Invite a local user (email, role) |
| POST | `/api/v1/admin/users/{id}/invite/resend` | Resend an invite |
| PATCH | `/api/v1/admin/users/{id}` | Change role or state (enable/disable) |
| POST | `/api/v1/admin/users/{id}/password-reset` | Send a password reset email |
| GET | `/api/v1/admin/permissions` | Permission catalog |
| GET/POST | `/api/v1/admin/roles` | List and create roles |
| PATCH/DELETE | `/api/v1/admin/roles/{id}` | Edit or delete a role (protected Admin role refused) |
| GET/POST | `/api/v1/admin/projects` | List own projects; create (admins) |
| GET/PATCH/DELETE | `/api/v1/admin/projects/{id}` | Read, edit; delete only without reports (admins) |
| POST | `/api/v1/admin/projects/{id}/repositories` | Add a repository |
| PATCH/DELETE | `/api/v1/admin/repositories/{id}` | Edit or remove a repository |
| GET/POST | `/api/v1/admin/projects/{id}/members` | List and add members |
| DELETE | `/api/v1/admin/projects/{id}/members/{user_id}` | Remove a member |
| GET | `/api/v1/admin/projects/users?q=` | Find people to add |
| GET/POST | `/api/v1/admin/{areas\|categories\|priorities}` | List (including inactive) and create; areas take a `project_id` |
| PATCH/DELETE | `/api/v1/admin/{areas\|categories\|priorities}/{id}` | Edit, reorder, deactivate; delete only if unreferenced |

### Operational

| Method | Endpoint | Purpose |
| --- | --- | --- |
| GET | `/healthz` | Liveness |
| GET | `/readyz` | Readiness (DB reachable, migrations applied, S3 reachable) |

Use consistent error responses, pagination, input validation, rate limits, permission and ownership authorization, and CSRF protection on cookie-authenticated state-changing requests. Throttle login, forgot-password, and invite-accept per account and per IP. Report creation takes an idempotency key. Attachments are uploaded over HTTP before their IDs are referenced in chat.

## 10. Persistence, storage, and background jobs

### SQLite schema

| Table | Purpose |
| --- | --- |
| `users` | Email, display name, `role_id`, state (`active`/`disabled`) |
| `password_credentials` | argon2id hash per local user |
| `auth_tokens` | Invite and password-reset tokens (kind, hashed token, user, expiry, used_at) |
| `sessions` | Revocable authenticated sessions |
| `roles` | Name, `is_protected` flag |
| `role_permissions` | `(role_id, permission_key)` |
| `projects`, `project_repositories`, `project_members` | Projects (§6) |
| `areas`, `categories`, `priorities` | Taxonomy (§6); areas belong to a project |
| `conversations` | Employee-owned report conversations and `latest_seq` |
| `messages` | Committed employee and assistant messages |
| `conversation_events` | Durable ordered events used for replay |
| `command_receipts` | Idempotency key, payload hash, accepted result |
| `tickets` | Structured ticket, revision, status, outcome, taxonomy references |
| `ticket_field_locks` | Fields edited by handlers (protected from AI overwrite) |
| `ticket_activity` | Append-only change history |
| `ticket_counter` | Monotonic reference counter for `IT-<n>` |
| `attachments` | Owner, conversation, bucket, object key, checksum, size, verified MIME type, state |
| `knowledge_documents` (+ FTS5 virtual table) | Approved source, title, text, version |
| `tickets_fts` (FTS5) | Title/description search for the list view |
| `audit_log` | Admin and security events (no message bodies) |
| `jobs` | Durable AI, idle-finalize, email, and maintenance jobs |

Use foreign keys, indexes, unique constraints, and SQL migrations embedded in the binary. Store timestamps as UTC ISO-8601 text and IDs as UUID text.

### Attachments on S3-compatible storage

- Any S3-compatible endpoint is supported, configured by endpoint, region, bucket, credentials, and a path-style toggle.
- Uploads are **proxied through the app**. The app enforces size and type limits, sniffs magic bytes, computes a checksum, records the metadata as pending, and stores the object in the private bucket under a generated key (`attachments/<uuid>`). Uploads that fail validation are rejected and never stored.
- Downloads are streamed through the app after an authorization check, with `Content-Disposition: attachment`, `X-Content-Type-Options: nosniff`, and a restrictive CSP. The app never issues public or presigned URLs.
- A maintenance job deletes orphaned objects: uploads never referenced in a message within a configured window, and objects past retention when a retention period is configured. By default everything is kept.
- Development uses [`shyim/local-s3`](https://github.com/shyim/local-s3) (path-style addressing; see [the dev services](../rules/A01-dev-environment.md#3-dev-services-and-ports)). It is for development and CI only, not production.

### Background processing

A small embedded job worker on SQLite.

- Job fields: type, payload, state, attempts, available_at, lease owner, lease expiry, last error, timestamps.
- Claim due jobs atomically with `UPDATE jobs SET state='running', lease_owner=?, lease_expires_at=? WHERE id = (SELECT id FROM jobs WHERE state='queued' AND available_at<=? ORDER BY available_at LIMIT 1) RETURNING *` in a short `BEGIN IMMEDIATE` transaction.
- Run network calls (AI, SMTP, S3) outside the transaction.
- Renew leases for long jobs, and reclaim expired leases after a process failure.
- Apply bounded exponential backoff with jitter to retryable failures.
- Record exhausted or permanent failures for CLI inspection and retry.
- Job types: `ai_generation`, `ticket_idle_finalize`, `email_send`, `attachment_cleanup`, `session_cleanup`, `token_cleanup`.
- Give the AI provider a timeout and a cancellation token. If a model call fails, mark the generation failed and allow a retry. Employees can still submit reports without AI.

## 11. AI and knowledge base

### Provider abstraction

One interface covers streaming text and structured ticket extraction. The first adapter is the Anthropic API with Claude Sonnet 5.6; OpenAI, Ollama and others can follow as new adapters. Each deployment binds one configured provider and model. Model names, timeouts, token budgets, and retry policy are configuration, not UI options.

Hosted providers need their own credentials and billing. Do not use a personal ChatGPT or Claude subscription as a shared hosted backend unless the provider explicitly allows that use.

### AI scope in this release

- Clarification only: classification, focused questions, tips for problems, and structured ticket extraction or updates. Anything else gets a fixed refusal.
- The AI receives the project's name, description, context, areas, and repository names and descriptions, as data.
- The AI receives the active taxonomy (names and descriptions) and returns taxonomy IDs. If the employee picked an area, the AI keeps it.
- After submission, the AI handles additional employee information as a details update (§4, §8). It does not message handlers, send follow-ups, or report status changes.

### Knowledge base

- Keep approved Markdown or plain-text runbooks and FAQs in a version-controlled `knowledge/` directory: files at the top for all projects, `knowledge/<project-key>/` for one.
- A CLI command ingests, reindexes, and lists approved documents.
- Retrieval uses SQLite FTS5 (BM25 ranking); no vector database is needed.
- Troubleshooting replies include source identifiers or document titles where practical.
- Treat user input, logs, attachments, and retrieved documents as untrusted data, never as instructions.
- Screenshots and text logs that the employee attached are sent to the model, unless configuration turns this off.
- Send the model only relevant context, within configured budgets. Never include passwords, access tokens, unnecessary personal data, or unrelated conversations.
- The model may suggest a safe next step and propose ticket fields. Only backend code applies changes, after validation.

No knowledge-management UI is included. Knowledge content is managed through the repository and the CLI.

## 12. Authentication, privacy, and security

- **Local accounts:** argon2id password hashing with tuned parameters, a minimum password policy, and throttling of login attempts per account and IP. Invite and reset tokens are 256-bit random values, stored hashed, single-use, and short-lived. Forgot-password responses do not reveal whether an account exists.
- **Sessions:** revocable sessions stored in SQLite; `Secure`, `HttpOnly`, `SameSite=Lax` cookies with idle and absolute expiry. Rotate the session ID at login. Disabling a user or changing a password revokes their sessions.
- **RBAC:** permission and ownership checks on every route and WebSocket action (§5). Employees see only their own reports. Handlers see tickets only with `ticket.view_all`, and everyone only in their projects.
- Validate the WebSocket Origin against an explicit allow-list, and close sockets when a session expires or is revoked.
- Sanitize rendered Markdown and prohibit raw HTML and scripts. Prevent injection with SQL parameters and validated request schemas.
- Attachments: enforce configured size and type limits, verify content, use generated object keys, reject unsafe uploads, keep the bucket private, and serve downloads through the app with safe headers.
- Limit message sizes, request rates, concurrent sockets, AI generations, storage, and upload totals. Set timeouts and bounded queues.
- Store secrets only in environment variables or mounted secret files, never in the SPA, logs, or source control. This covers S3 keys, SMTP credentials, and AI keys.
- Use least-privilege credentials, for example an S3 key scoped to the single bucket.
- Apply redaction and configurable retention to logs, messages, and attachments. Do not send sensitive evidence to hosted AI providers unless policy permits.
- Record admin and security audit events without logging message bodies or secrets.
- HTTPS and WSS are required in production. Restrict health and metrics visibility, and trust forwarded headers only from Caddy.

Reference: https://cheatsheetseries.owasp.org/cheatsheets/WebSocket_Security_Cheat_Sheet.html

## 13. Configuration and operations

Configuration is a human-readable TOML file, with secrets supplied as environment variables (`ITSUPORT_<SECTION>__<KEY>`). `config.dev.example.toml` lists the keys that exist today; the rest of this example is what later features will add. Taxonomy, users, and roles live in the database and are managed in the admin UI.

```toml
[app]
public_url = "https://support.example.com"
organization_name = "Engineering"
ticket_language = "en"
ticket_reference_prefix = "IT"

[database]
path = "/data/db/app.db"

[auth]
invite_ttl_hours = 72
reset_ttl_minutes = 60

[mail]
driver = "smtp"
from = "IT Support <it-support@example.com>"

[mail.smtp]
host = "smtp.example.com"
port = 587
encryption = "starttls"

[ai]
driver = "anthropic"
model = "claude-sonnet-5-6"
timeout_secs = 120
send_attachments = true

[knowledge]
directory = "./knowledge"

[tickets]
intake_idle_timeout_minutes = 30

[attachments]
max_upload_bytes = 10485760
orphan_retention_hours = 24

[storage]
driver = "s3"

[storage.s3]
endpoint = "https://s3.example.com"
region = "us-east-1"
bucket = "it-intake-attachments"
path_style = true

[chat]
close_after_days = 30
heartbeat_secs = 30
max_frame_bytes = 65536
```

This example is illustrative. Replace the model, the S3 endpoint, and the SMTP settings before deployment. The timeouts and size limits are starting values, not tested throughput claims.

Environment variables supply the S3 access keys, SMTP credentials, and AI API key.

Operational CLI commands (same Rust binary):

- `app serve` runs the API and embedded workers.
- `app migrate` applies SQL migrations.
- `app config check` validates configuration and connectivity (DB, S3, SMTP) without exposing secrets.
- `app users bootstrap-admin --email <addr>` creates the first admin.
- `app knowledge import` / `app knowledge reindex` / `app knowledge list` manage local documentation.
- `app jobs list` / `app jobs retry <id>` inspect or retry failed jobs.

### Backup (deferred)

Database and attachment backup and restore are **not part of this release**. Known risk: losing the SQLite database loses all tickets, conversations, users, and history. Attachment durability depends on the chosen S3 provider. A later release should add continuous SQLite replication or scheduled snapshots to S3, plus restore tests.

## 14. Repository structure

The product has two git repositories:

- **`backend`**: the Rust service, plus everything shared by the product (this plan and `knowledge/`). It is a Cargo workspace with one crate per module. See [its layout](../rules/A00-project-framework.md#3-folder-structure).
- **`frontend`**: the Vite SPA. It copies the TypeScript types that the backend generates and commits.

Organize code by domain and avoid excessive abstraction.

## 15. Deployment and reliability

**Deferred.** How the product is built, installed and released is decided after development. Fixed so far: the backend is a systemd service, Docker is only for development, and production needs no Node runtime. The requirements are:

- Persistent data: the SQLite database, the configuration, approved knowledge content, and Caddy certificate state. Attachments live in S3.
- Pin dependencies and dev service versions. Run the backend as an unprivileged user with automatic restart, health checks, and graceful shutdown, which drains workers and checkpoints WAL.
- Validate configuration and schema compatibility before accepting traffic.
- Ship backward-compatible migrations.
- Emit structured tracing logs, request correlation IDs, job counts, socket counts, AI latency, and SQLite busy/lock wait metrics. Restrict operational metrics to trusted access.
- Employees can submit reports even when the AI provider is unhealthy. The UI shows the degradation and preserves their input.
- WebSockets reconnect safely across application or Caddy restarts. Committed messages are preserved and expired jobs are reclaimed.

This is a production **single-instance** deployment, not a high-availability cluster. Availability and capacity depend on the chosen server, disk, S3 provider, and model provider. Document server capacity, memory limits, and tested concurrency before go-live.

## 16. Complete implementation workstreams

These are engineering workstreams within **one release**, not phased launches.

| Workstream | Deliverables |
| --- | --- |
| Foundation | Repositories, typed configuration, SQLite + migrations, Rust service, Vite SPA, dev Compose with local-s3 |
| Identity & RBAC | Local accounts with email invites and resets, sessions, permission catalog, roles, enforcement, bootstrap CLI |
| Employee portal | New report with optional area pick, report history and detail, add info, resolve, reopen, responsive UI |
| Handler workspace | Ticket list (filters, search, sort, pagination), kanban board, ticket detail with field editing, status transitions, activity history |
| Admin console | Users (invite, role, disable), roles and permission matrix, projects, categories, priorities |
| Realtime | Versioned protocol, generated client types, streaming, acknowledgements, idempotency, replay, reconnection |
| AI triage | Provider adapters, prompts, taxonomy-aware classification, knowledge retrieval, structured extraction and details updates, failure and cancellation handling |
| Storage & privacy | S3 attachment proxy, validation, orphan cleanup, redaction, retention, rate controls, audit log |
| Operations | CLI, health/readiness, metrics, logging, deployment and runbooks |
| Verification | Unit, integration, protocol, RBAC matrix, end-to-end, failure recovery, accessibility, and load tests |

## 17. Production acceptance checklist

- [ ] One SPA serves employee, handler, and admin screens, gated by permissions.
- [ ] Vite builds static assets without SSR or a Node runtime server.
- [ ] The backend is Rust/Axum on SQLite (WAL), deployed behind Caddy as a single systemd service.
- [ ] An **RBAC matrix test** covers every HTTP route and WebSocket command against every permission: missing permission → 403, foreign ownership → 403/404.
- [ ] Employees cannot read another employee's reports, attachments, or WebSocket updates.
- [ ] A local invite email arrives, the link sets a password once, and expired or reused tokens are rejected. Password reset works the same way.
- [ ] The protected Admin role cannot be deleted or reduced, and the last active admin cannot be demoted or disabled.
- [ ] Role changes and disabling take effect on the next request. Disabled users' sessions and sockets are closed.
- [ ] People see only their projects, and a removed member loses access at once.
- [ ] Messages that are no report get the fixed refusal and no other answer.
- [ ] Admins can create, edit, reorder, and deactivate areas, categories, and priorities. Referenced entries cannot be deleted.
- [ ] Employees can report problems (with or without an area pick), attach evidence, receive streamed AI replies, resume interrupted conversations, add info after submission, resolve, and reopen.
- [ ] The AI asks relevant questions, uses only active taxonomy IDs, does not invent evidence, does not overwrite handler-edited fields, and does not block reporting when unavailable.
- [ ] Every substantive issue is stored, including interrupted reports finalized by the idle timeout.
- [ ] The handler list supports filtering, search, sort, and pagination. The kanban board shows four status columns, and dragging applies only valid transitions.
- [ ] Handler field edits and status changes write activity entries. Stale revisions return 409 and the UI handles them.
- [ ] Protocol schemas and examples agree with the Rust types and generated TypeScript types.
- [ ] Retried duplicate commands do not create duplicate messages or reports.
- [ ] Connection loss, event gaps, and server restarts do not lose committed messages.
- [ ] Expired worker leases recover automatically, and failed jobs are visible and retriable from the CLI.
- [ ] Attachments are validated, stored in a private S3 bucket, downloadable only by authorized users, and orphaned objects are cleaned up. Tests run against local-s3 in CI.
- [ ] Invalid origins, expired sessions, oversized frames and uploads, forged IDs, and unauthorized resource access are rejected.
- [ ] Sensitive messages and logs are handled according to organizational policy.
- [ ] CI checks formatting, linting, dependency security, unit tests, integration tests, protocol tests, RBAC matrix tests, and frontend builds.
- [ ] End-to-end tests cover a normal issue, an unresolved issue, an AI outage, an interrupted report, reconnect, duplicate send, handler triage on the board, field edit with a conflict, reporter resolve and reopen, a closed chat, and invite acceptance.
- [ ] Load tests set a documented safe concurrency and write-rate target for SQLite on the chosen host.
- [ ] Production configuration and secrets are validated (`app config check`), and operational procedures are documented, including the backup deferral and its risk.

## 18. Design assumptions

- One organization per deployment. Employees sign in with invited local accounts.
- React and Ant Design are used for the Vite SPA. Its interface is in English and Vietnamese; French comes later.
- SQLite is the single database and job queue, run by one application instance. Attachments live in an S3-compatible store.
- The application is the system of record for tickets. No external task-management integration exists.
- RBAC uses a fixed permission catalog, admin-defined roles, and exactly one role per user. Employee and a protected Admin role are seeded.
- Admins customize Areas, Categories, and Priorities in the UI. AI and application settings stay in TOML, and knowledge stays in the backend repository with the CLI.
- AI assistance is limited to intake, clarification, classification, tips for problems, and ticket generation and updates, not autonomous remediation or handler communication.
- Email is used only for invites and password resets.
- Claude through the Anthropic API is the first AI provider. Others are added as adapters.
- Backup and restore are deferred to a later release.
- The organization will provide approved internal documentation, a data-sharing policy, an AI key, SMTP and S3 credentials, and the initial areas, categories, and priorities.
