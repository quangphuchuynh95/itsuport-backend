use clap::Parser;
use itsuport_backend::cli::Cli;

fn main() -> anyhow::Result<()> {
    // Before the config is read: `.env` never overrides the real environment (rules/A02 §1.2).
    dotenvy::dotenv().ok();
    itsuport_backend::commands::run(Cli::parse())
}
