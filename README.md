# itsuport backend

Internal IT issue intake and handling: Rust, Axum and SQLite. The web app is the `frontend` repository.

```sh
./setup-worktree                     # Cargo target and config.toml
docker compose -f docker-compose.dev.yaml up -d --wait   # file storage and mail
./no-parallel cargo run -- migrate   # creates data/app.db
./no-parallel cargo run -- users bootstrap-admin --email you@example.com
                                     # the invite arrives at http://localhost:55446
./no-parallel cargo run -- serve     # http://127.0.0.1:3520/healthz
```

- [Product plan](docs/product-plan.md): what to build
- [Claude API](playbooks/claude-api.md): from canned answers to the real AI
- [Operations](playbooks/operations.md) and [load test](playbooks/load-test.md)
- [Project rules](RULES.md): how to build it
