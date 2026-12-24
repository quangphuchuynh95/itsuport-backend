//! Command-line interface of the `app` binary (rules/A00 §6).

use std::path::PathBuf;

use clap::{Parser, Subcommand};

/// Internal IT issue intake and handling.
#[derive(Debug, Parser)]
#[command(name = "app", version, about)]
pub struct Cli {
    /// Config file to use instead of /etc/itsuport/config.toml or ./config.toml.
    #[arg(long, global = true, value_name = "PATH")]
    pub config: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Run the HTTP server.
    Serve,
    /// Apply all pending schema migrations.
    Migrate,
    /// Inspect the configuration.
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
    /// Write the TypeScript wire types. Needs no config or database.
    ExportTs {
        /// The folder to write `index.ts` into.
        #[arg(long, value_name = "DIR", default_value = "typescript")]
        output: PathBuf,
    },
}

#[derive(Debug, Subcommand, PartialEq, Eq)]
pub enum ConfigAction {
    /// Validate the config and check that the database opens and is migrated.
    Check,
}

#[cfg(test)]
mod tests;
