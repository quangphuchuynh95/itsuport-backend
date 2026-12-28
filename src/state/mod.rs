//! The composition root: what the app builds once and shares.

use std::sync::Arc;

use anyhow::Context;
use itsuport_attachments::AttachmentServices;
use itsuport_chat::{ChatContext, ChatHub, ChatServices, ConversationGate, TicketEvents};
use itsuport_core::clock::{Clock, SystemClock};
use itsuport_core::config::AppConfig;
use itsuport_core::db::Db;
use itsuport_core::events::Publisher;
use itsuport_core::jobs::{JobQueue, Worker};
use itsuport_core::mail::{self, Mailer};
use itsuport_core::rate_limit::RateLimiter;
use itsuport_core::storage::{self, ObjectStorage};
use itsuport_identity::{IdentityContext, IdentityServices};
use itsuport_integrations::ai::{self, AiProvider, MaskedAi};
use itsuport_knowledge::KnowledgeServices;
use itsuport_projects::ProjectServices;
use itsuport_taxonomy::TaxonomyServices;
use itsuport_tickets::TicketServices;

use crate::modules;

/// The outside world behind our traits. Tests bring their own.
#[derive(Debug, Clone)]
pub struct Adapters {
    pub clock: Arc<dyn Clock>,
    pub storage: Arc<dyn ObjectStorage>,
    pub mailer: Arc<dyn Mailer>,
    pub ai: Arc<dyn AiProvider>,
}

impl Adapters {
    /// The adapters that the config names. Nothing is contacted yet.
    ///
    /// # Errors
    /// The settings of an adapter are invalid.
    pub fn from_config(config: &AppConfig) -> anyhow::Result<Self> {
        Ok(Self {
            clock: Arc::new(SystemClock),
            storage: storage::build(&config.storage).context("invalid [storage] settings")?,
            mailer: mail::build(&config.mail).context("invalid [mail] settings")?,
            ai: ai::build(&config.ai).context("invalid [ai] settings")?,
        })
    }
}

/// Shared by the router. Modules receive their own services struct, never this type (rules/A00 §2).
#[derive(Debug, Clone)]
pub struct AppState {
    pub config: Arc<AppConfig>,
    pub db: Db,
    pub adapters: Adapters,
    pub jobs: JobQueue,
    pub identity: IdentityServices,
    pub projects: ProjectServices,
    pub taxonomy: TaxonomyServices,
    pub attachments: AttachmentServices,
    pub tickets: TicketServices,
    pub knowledge: KnowledgeServices,
    pub chat: ChatServices,
}

fn identity(
    config: &AppConfig,
    db: &Db,
    adapters: &Adapters,
    jobs: &JobQueue,
    limiter: &Arc<RateLimiter>,
    hub: &ChatHub,
) -> IdentityServices {
    IdentityServices::new(IdentityContext {
        db: db.clone(),
        clock: adapters.clock.clone(),
        jobs: jobs.clone(),
        mailer: adapters.mailer.clone(),
        limiter: limiter.clone(),
        app: Arc::new(config.app.clone()),
        config: config.auth.clone(),
        catalog: modules::permissions(),
        access_changed: Publisher::new(vec![Arc::new(hub.clone())]),
    })
}

impl AppState {
    #[must_use]
    pub fn new(config: AppConfig, db: Db, mut adapters: Adapters) -> Self {
        // Here and not in `ai::build`, so that every provider is masked, also one that a test brings.
        adapters.ai = Arc::new(MaskedAi::new(adapters.ai));
        let config = Arc::new(config);
        let clock = Arc::clone(&adapters.clock);
        let jobs = JobQueue::new(clock.clone(), config.jobs.max_attempts);
        let limiter = Arc::new(RateLimiter::new(config.rate_limit.clone(), clock.clone()));
        // Chat listens to the modules below it, so its listeners exist before them (rules/B03 §5).
        let hub = ChatHub::new();
        let identity = identity(&config, &db, &adapters, &jobs, &limiter, &hub);
        let projects = ProjectServices::new(
            db.clone(),
            clock.clone(),
            identity.clone(),
            Publisher::new(vec![Arc::new(hub.clone())]),
        );
        let gate = ConversationGate::new(db.clone(), clock.clone(), projects.clone(), &config.chat);
        let taxonomy = TaxonomyServices::new(db.clone(), clock.clone(), projects.clone());
        let attachments = AttachmentServices::new(
            db.clone(),
            clock.clone(),
            adapters.storage.clone(),
            limiter.clone(),
            Arc::new(gate.clone()),
            config.attachments.clone(),
        );
        let tickets = TicketServices::new(
            db.clone(),
            clock.clone(),
            identity.clone(),
            projects.clone(),
            taxonomy.clone(),
            Publisher::new(vec![Arc::new(TicketEvents::new(clock.clone(), hub.clone()))]),
            config.app.ticket_reference_prefix.clone(),
        );
        let knowledge = KnowledgeServices::new(db.clone(), clock.clone());
        let chat = ChatServices::new(ChatContext {
            db: db.clone(),
            clock,
            jobs: jobs.clone(),
            limiter,
            config: config.clone(),
            authenticator: identity.authenticator(),
            hub,
            gate,
            ai: adapters.ai.clone(),
            projects: projects.clone(),
            taxonomy: taxonomy.clone(),
            attachments: attachments.clone(),
            tickets: tickets.clone(),
            knowledge: knowledge.clone(),
        });
        Self {
            config,
            db,
            adapters,
            jobs,
            identity,
            projects,
            taxonomy,
            attachments,
            tickets,
            knowledge,
            chat,
        }
    }

    /// The worker with every job of every module.
    #[must_use]
    pub fn worker(&self) -> Arc<Worker> {
        Arc::new(Worker::new(
            self.db.clone(),
            self.jobs.clone(),
            modules::jobs(self),
            self.adapters.clock.clone(),
            self.config.jobs.clone(),
        ))
    }
}
