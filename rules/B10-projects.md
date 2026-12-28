# B10 — Projects

Details: [product plan §6](../docs/product-plan.md#6-projects-and-taxonomy). The code is in `crates/projects`.

## 1. Data

- A project has a name, a description, a context, repositories, areas and members. Every report belongs to exactly one project
  and never moves.
- The key names the project's [knowledge folder](B07-ai-and-knowledge.md#4-knowledge), so it never changes.
- A project with reports can only be deactivated. It then takes no new reports; everything else keeps working.
- Repositories are descriptions for people and the AI. Nothing reads their code. An address with a password or token is refused.

## 2. Access

- `ProjectServices::scope` is the only place that decides who may see which project: the protected `Admin` role sees all,
  everyone else the projects they are a member of. It is read from the database on every request, without a cache.
- The scope comes on top of permissions and ownership. A handler sees only the tickets of their projects, and a removed
  member loses their own reports too.
- Whatever is outside the scope does not exist: answer `404`, leave it out of lists, counts and names.
- Every new query over tickets, conversations, files or areas takes the scope. `ProjectScope` defaults to nothing, so a
  forgotten one shows too little.
- Adding or removing a member publishes `AccessChanged`, and open sockets check again.

## 3. Managing

- `project.manage` covers the content, repositories, areas and members of the caller's own projects.
- Only admins create and delete projects and change `sort_order` and `active`: `403` for other managers.
- Only managers read the context. Changes write an audit entry without the text.
