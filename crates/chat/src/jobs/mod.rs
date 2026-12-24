//! The AI's turn and the reports nobody works on.

use async_trait::async_trait;
use itsuport_core::error::AppError;
use itsuport_core::jobs::{Job, JobContext, JobError, NoPayload};
use serde::{Deserialize, Serialize};

use crate::service::ChatServices;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenerationPayload {
    pub conversation_id: String,
}

/// Lets the AI answer the newest messages of a conversation.
#[derive(Debug)]
pub struct AiGeneration {
    services: ChatServices,
}

impl AiGeneration {
    pub fn new(services: ChatServices) -> Self {
        Self { services }
    }
}

#[async_trait]
impl Job for AiGeneration {
    const KIND: &'static str = "ai_generation";
    type Payload = GenerationPayload;

    async fn run(&self, job: &JobContext, payload: GenerationPayload) -> Result<(), JobError> {
        self.services.generate(job, &payload.conversation_id).await
    }

    async fn on_failed(&self, payload: GenerationPayload) -> Result<(), AppError> {
        self.services.give_up(&payload.conversation_id).await
    }
}

/// Submits abandoned reports.
#[derive(Debug)]
pub struct TicketIdleFinalize {
    services: ChatServices,
}

impl TicketIdleFinalize {
    pub fn new(services: ChatServices) -> Self {
        Self { services }
    }
}

#[async_trait]
impl Job for TicketIdleFinalize {
    const KIND: &'static str = "ticket_idle_finalize";
    type Payload = NoPayload;

    async fn run(&self, _job: &JobContext, _payload: NoPayload) -> Result<(), JobError> {
        Ok(self.services.submit_idle().await?)
    }
}

/// Deletes what `[retention]` no longer allows.
#[derive(Debug)]
pub struct ReportRetention {
    services: ChatServices,
}

impl ReportRetention {
    pub fn new(services: ChatServices) -> Self {
        Self { services }
    }
}

#[async_trait]
impl Job for ReportRetention {
    const KIND: &'static str = "report_retention";
    type Payload = NoPayload;

    async fn run(&self, _job: &JobContext, _payload: NoPayload) -> Result<(), JobError> {
        Ok(self.services.apply_retention().await?)
    }
}
