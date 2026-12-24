use async_trait::async_trait;
use itsuport_core::jobs::{Job, JobContext, JobError, NoPayload};

use crate::service::AttachmentServices;

/// Deletes uploads that no message used in time, and files whose deletion was interrupted.
#[derive(Debug)]
pub struct AttachmentCleanup {
    services: AttachmentServices,
}

impl AttachmentCleanup {
    pub fn new(services: AttachmentServices) -> Self {
        Self { services }
    }
}

#[async_trait]
impl Job for AttachmentCleanup {
    const KIND: &'static str = "attachment_cleanup";
    type Payload = NoPayload;

    async fn run(&self, _job: &JobContext, _payload: NoPayload) -> Result<(), JobError> {
        Ok(self.services.clean_up().await?)
    }
}
