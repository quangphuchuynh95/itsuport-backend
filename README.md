# itsuport backend

Internal IT issue intake and handling: Rust, Axum and SQLite. The web app is the `frontend` repository.

```sh
./setup-worktree                     # Cargo target and config.toml
./no-parallel cargo run -- migrate   # creates data/app.db
./no-parallel cargo run -- serve     # http://127.0.0.1:3520/healthz
```

- [Product plan](docs/product-plan.md): what to build
- [Project rules](RULES.md): how to build it
- [Deployment](rules/B08-deployment.md)
