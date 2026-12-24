//! Runs the subcommand chosen on the command line (rules/A00 §6).

mod check_config;
mod export_ts;
mod metrics;
mod migrate;
mod operate;
mod serve;

use anyhow::Context;
use itsuport_core::config::AppConfig;
use itsuport_core::db::Db;
use itsuport_core::telemetry;

use crate::cli::{Cli, Command, ConfigAction};
use crate::state::{Adapters, AppState};

pub use check_config::check_config;
pub use export_ts::export_ts;
pub use migrate::migrate;
pub use operate::{jobs, knowledge, users};
pub use serve::serve;

/// Loads the config, sets up logging and runs the subcommand. `export-ts` needs neither.
///
/// # Errors
/// The config is invalid, the runtime cannot start, or the subcommand fails.
pub fn run(cli: Cli) -> anyhow::Result<()> {
    if let Command::ExportTs { output } = &cli.command {
        return export_ts(output);
    }
    let config = AppConfig::load(cli.config.as_deref())?;
    telemetry::init(&config.log).context("cannot set up logging")?;
    tokio::runtime::Runtime::new()
        .context("cannot start the async runtime")?
        .block_on(dispatch(cli.command, config))
}

fn state(config: AppConfig, db: &Db) -> anyhow::Result<AppState> {
    let adapters = Adapters::from_config(&config)?;
    Ok(AppState::new(config, db.clone(), adapters))
}

/// Runs a subcommand that needs the config.
async fn dispatch(command: Command, config: AppConfig) -> anyhow::Result<()> {
    let db = Db::open(&config.database).await?;
    let out = &mut std::io::stdout();
    let result = match command {
        Command::Serve => serve(config, db.clone(), crate::server::shutdown_signal()).await,
        Command::Migrate => migrate(&db).await,
        Command::Config {
            action: ConfigAction::Check,
        } => check_config(&config, &db, out).await,
        Command::Jobs { action } => jobs(&state(config, &db)?, action, out).await,
        Command::Users { action } => users(&state(config, &db)?, action, out).await,
        Command::Knowledge { action } => knowledge(&state(config, &db)?, action, out).await,
        Command::ExportTs { .. } => Ok(()),
    };
    db.close().await;
    result
}
