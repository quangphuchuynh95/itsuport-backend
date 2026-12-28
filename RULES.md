# Project rules

## Philosophy

- Write readable code using established conventions. Name files and folders by domain so their paths are predictable.
- Keep related behaviour together. Reuse a helper when callers share the behaviour and the call site explains its role.
- Make entry points easy to find. Avoid chains of thin wrappers, generated code (except the [TypeScript types](rules/B01-api-conventions.md#7-typescript-types)), snapshots, fixtures and inline data.
- Keep logs short and searches targeted. Filter command output to the relevant lines.
- Keep agent instructions short. Give each rule one home and link to it from related documents.
- Put every third-party service except SQLite behind [our own abstraction](rules/A00-project-framework.md#21-third-party-services),
  so that a compatible service can replace it.
- Resolve unclear requirements before planning a change.

## Must-read documents

Read all A rules before a change and each applicable B rule. Name new rule files `ANN-topic.md` or `BNN-topic.md`.
The [product plan](docs/product-plan.md) says what to build; the rules say how. When they disagree, ask.

| Rule | Covers |
| --- | --- |
| [A00](rules/A00-project-framework.md) | Stack, architecture, crates, layout, naming, size limits, tests |
| [A01](rules/A01-dev-environment.md) | Toolchain, dev services, worktrees, validation, dependencies |
| [A02](rules/A02-errors-config-logging.md) | Config, errors, logging |
| [B01](rules/B01-api-conventions.md) | REST, pagination, revisions, idempotency, TypeScript types |
| [B02](rules/B02-auth-rbac.md) | Accounts, sessions, permissions, guards, audit |
| [B03](rules/B03-jobs-and-events.md) | Jobs, worker, events between modules |
| [B04](rules/B04-storage.md) | Attachments and object storage |
| [B05](rules/B05-websocket-protocol.md) | Intake WebSocket protocol |
| [B06](rules/B06-tickets-and-taxonomy.md) | Ticket lifecycle, field locks, activity, taxonomy |
| [B07](rules/B07-ai-and-knowledge.md) | AI providers, untrusted input, knowledge search |
| [B09](rules/B09-sqlite.md) | Database access, transactions, migrations |
| [B10](rules/B10-projects.md) | Projects, members, who sees what |

A rule marked **Not built yet** is a decision to follow when the feature is written. Remove the mark in the change
that builds it.

## Workflow

1. Create a task branch `feat-{yyyy}-{MM}-{DD}--{HH}-{mm}--{slug}` at `~/.worktrees/itsuport/backend/{branch}`.
2. Run `./setup-worktree` there and follow the [shared Cargo workflow](rules/A01-dev-environment.md#41-shared-cargo-target).
   Use a conventional commit for each step after its targeted checks.
3. When a change touches the wire types, [export them](rules/B01-api-conventions.md#7-typescript-types) and say in the
   hand-off that the frontend must sync.
4. Run [targeted checks](rules/A01-dev-environment.md#51-targeted-checks) for the changed files.
   Get explicit user confirmation before any [full project scan](rules/A01-dev-environment.md#52-full-project-scans).

## Backlog

- Store ideas for future work in `backlogs/`, one Markdown file per idea.
- Name each file `T{XXXX}-{title}.md` with a lowercase, hyphen-separated title. Start at `0001`
  and increment the four-digit, zero-padded number for each new entry. Check Git history for
  previously assigned numbers, including entries that have been removed.
- When an idea is implemented, capture the lasting details in the relevant code and rules.
  Delete the backlog entry in the same change.
