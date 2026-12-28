//! `app jobs`, `app users` and `app knowledge`: operations on the database of a running or stopped app.

use std::collections::BTreeSet;
use std::io::Write;

use anyhow::{Context, bail};
use itsuport_core::error::{AppError, ErrorCode};
use itsuport_core::jobs::JobStore;

use crate::cli::{JobsAction, KnowledgeAction, UsersAction};
use crate::state::AppState;

/// Rows that `app jobs list` prints.
const MAX_JOBS: u32 = 200;

/// # Errors
/// The job is unknown or not failed, or the database fails.
pub async fn jobs(state: &AppState, action: JobsAction, out: &mut impl Write) -> anyhow::Result<()> {
    let store = JobStore::new(state.db.clone());
    match action {
        JobsAction::List { state } => {
            for (state, count) in store.counts().await? {
                writeln!(out, "{state}: {count}")?;
            }
            for job in store.list(Some(&state), MAX_JOBS).await? {
                let error = job.last_error.unwrap_or_default();
                writeln!(out, "{}  {}  attempts={}  {error}", job.id, job.kind, job.attempts)?;
            }
        }
        JobsAction::Retry { id } => {
            if !store.requeue(&id, state.adapters.clock.now()).await? {
                bail!("there is no failed job {id}, or the same work is already queued");
            }
            writeln!(out, "queued")?;
        }
    }
    Ok(())
}

/// # Errors
/// The address is invalid or already has access, or the invite cannot be sent.
pub async fn users(state: &AppState, action: UsersAction, out: &mut impl Write) -> anyhow::Result<()> {
    let UsersAction::BootstrapAdmin { email } = action;
    match state.identity.bootstrap().run(&email).await {
        Ok(Some(link)) => writeln!(out, "Mail is not configured. Open this link to set a password:\n{link}")?,
        Ok(None) => writeln!(out, "The invite is on its way to {email}.")?,
        Err(AppError::InvalidFields(_)) => bail!("{email} is not a mail address"),
        Err(error) if error.code() == ErrorCode::Conflict => bail!("{email} already has an account"),
        Err(error) => return Err(error).context("cannot create the admin"),
    }
    Ok(())
}

/// A folder that is no project key is a likely typing mistake: nobody ever gets its documents.
async fn warn_of_unknown_folders(state: &AppState, out: &mut impl Write) -> anyhow::Result<()> {
    let projects = state.projects.all().await?;
    let documents = state.knowledge.list().await?;
    let folders: BTreeSet<String> = documents.into_iter().filter_map(|document| document.folder).collect();
    for folder in folders {
        if !projects.iter().any(|project| project.key == folder) {
            writeln!(
                out,
                "warning: no project has the key {folder}, so its documents are not used"
            )?;
        }
    }
    Ok(())
}

/// # Errors
/// A file cannot be read, or the database fails.
pub async fn knowledge(state: &AppState, action: KnowledgeAction, out: &mut impl Write) -> anyhow::Result<()> {
    match action {
        KnowledgeAction::Import { directory } => {
            let directory = directory.as_deref().unwrap_or(&state.config.knowledge.directory);
            let report = state.knowledge.import(directory).await?;
            for source in &report.changed {
                writeln!(out, "imported {source}")?;
            }
            for source in &report.removed {
                writeln!(out, "removed {source}")?;
            }
            writeln!(out, "{} unchanged", report.unchanged)?;
            warn_of_unknown_folders(state, out).await?;
        }
        KnowledgeAction::Reindex => writeln!(out, "{} documents indexed", state.knowledge.reindex().await?)?,
        KnowledgeAction::List => {
            for document in state.knowledge.list().await? {
                let version = document.version.get(..12).unwrap_or_default();
                writeln!(
                    out,
                    "{}  {}  {version}  {}",
                    document.updated_at, document.source, document.title
                )?;
            }
        }
    }
    Ok(())
}
