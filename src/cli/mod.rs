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
    /// Inspect and retry background jobs.
    Jobs {
        #[command(subcommand)]
        action: JobsAction,
    },
    /// Manage accounts.
    Users {
        #[command(subcommand)]
        action: UsersAction,
    },
    /// Manage the documents that the AI may quote.
    Knowledge {
        #[command(subcommand)]
        action: KnowledgeAction,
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
    /// Validate the config and check the database, the file storage and the mail server.
    Check,
}

#[derive(Debug, Subcommand, PartialEq, Eq)]
pub enum JobsAction {
    /// Count the jobs by state and list those of one state.
    List {
        #[arg(long, default_value = "failed", value_parser = ["queued", "running", "done", "failed"])]
        state: String,
    },
    /// Queue a failed job again.
    Retry { id: String },
}

#[derive(Debug, Subcommand, PartialEq, Eq)]
pub enum UsersAction {
    /// Create the first admin and send the invite, or print its link when mail is not configured.
    BootstrapAdmin {
        #[arg(long)]
        email: String,
    },
}

#[derive(Debug, Subcommand, PartialEq, Eq)]
pub enum KnowledgeAction {
    /// Make the database match the folder.
    Import {
        /// Instead of `knowledge.directory`.
        #[arg(long, value_name = "DIR")]
        directory: Option<PathBuf>,
    },
    /// Split and index the stored documents again.
    Reindex,
    List,
}

#[cfg(test)]
mod tests;
