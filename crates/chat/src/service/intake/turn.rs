//! Runs one generation from its start to a committed end.

use itsuport_core::db::new_id;
use itsuport_core::error::AppError;
use itsuport_core::jobs::{JobContext, JobError};
use itsuport_tickets::ActorKind;

use super::answer::Answer;
use crate::dto::{FailureCode, GenerationFailed, GenerationRef, Message, MessageRole, ServerEvent};
use crate::repository::{conversations, events, generations, messages};
use crate::service::ChatServices;

fn failure_event(generation: &GenerationRef, code: FailureCode) -> ServerEvent {
    if code == FailureCode::Cancelled {
        return ServerEvent::GenerationCancelled(generation.clone());
    }
    ServerEvent::GenerationFailed(GenerationFailed {
        generation_id: generation.generation_id.clone(),
        code,
    })
}

impl ChatServices {
    /// Answers the newest messages. Failures of the AI are an outcome, not an error: the employee can try again.
    pub(crate) async fn generate(&self, job: &JobContext, conversation_id: &str) -> Result<(), JobError> {
        let Some((generation, up_to_seq)) = self.start(conversation_id).await? else {
            return Ok(());
        };
        let hub = &self.context.hub;
        let token = hub.start_generation(&generation.generation_id);
        // A cancellation from before the token existed is seen in `finish`.
        let result = tokio::select! {
            () = token.cancelled() => Err(FailureCode::Cancelled),
            result = self.answer(conversation_id, &generation) => result.map_err(|error| {
                tracing::warn!(%error, generation_id = %generation.generation_id, "the AI did not answer");
                error.code()
            }),
        };
        hub.end_generation(&generation.generation_id);
        self.finish(job, conversation_id, &generation, up_to_seq, result).await
    }

    /// Commits the start. `None` when every message has an answer.
    async fn start(&self, conversation_id: &str) -> Result<Option<(GenerationRef, i64)>, AppError> {
        let context = &self.context;
        let now = context.clock.now();
        let mut tx = context.db.begin_write().await?;
        let newest = messages::latest_employee_seq(&mut *tx, conversation_id).await?;
        let previous = generations::latest(&mut *tx, conversation_id).await?;
        if let Some(previous) = previous {
            if previous.is_active() {
                // Only one job runs per conversation, so its worker is gone.
                let code = if previous.cancel_requested {
                    FailureCode::Cancelled
                } else {
                    FailureCode::Interrupted
                };
                generations::finish(&mut tx, &previous.id, Some(code), now).await?;
                let event = failure_event(&previous.reference(), code);
                events::append(&mut tx, conversation_id, &event, now).await?;
            } else if previous.failure_code.is_none() && previous.up_to_seq >= newest {
                return Ok(None);
            }
        }
        if newest == 0 {
            return Ok(None);
        }
        let generation = GenerationRef {
            generation_id: new_id(),
            message_id: new_id(),
        };
        generations::insert(&mut tx, conversation_id, &generation, newest, now).await?;
        let event = ServerEvent::GenerationStarted(generation.clone());
        events::append(&mut tx, conversation_id, &event, now).await?;
        tx.commit().await?;
        context.hub.committed(conversation_id);
        Ok(Some((generation, newest)))
    }

    /// Commits the reply or the failure together with the end of the job. A reply that says the report is ready also
    /// submits it, unless the employee has written again: then the next turn decides.
    async fn finish(
        &self,
        job: &JobContext,
        conversation_id: &str,
        generation: &GenerationRef,
        up_to_seq: i64,
        result: Result<Answer, FailureCode>,
    ) -> Result<(), JobError> {
        let context = &self.context;
        let now = context.clock.now();
        let mut tx = context.db.begin_write().await?;
        let row = generations::latest(&mut *tx, conversation_id).await?;
        let Some(row) = row.filter(|row| row.id == generation.generation_id && row.is_active()) else {
            return Err(JobError::LeaseLost);
        };
        let result = if row.cancel_requested {
            Err(FailureCode::Cancelled)
        } else {
            result
        };
        generations::finish(&mut tx, &row.id, result.as_ref().err().copied(), now).await?;
        let has_newer = messages::latest_employee_seq(&mut *tx, conversation_id).await? > up_to_seq;
        let mut submitted = None;
        match result {
            Ok(answer) => {
                let message = Message {
                    message_id: generation.message_id.clone(),
                    generation_id: Some(generation.generation_id.clone()),
                    role: MessageRole::Assistant,
                    text: answer.text,
                    questions: Some(answer.questions).filter(|questions| !questions.is_empty()),
                    attachments: Vec::new(),
                    created_at: now,
                };
                let seq = events::next_seq(&mut tx, conversation_id).await?;
                messages::insert(&mut tx, conversation_id, seq, &message).await?;
                let event = ServerEvent::MessageCreated(message);
                events::insert(&mut tx, conversation_id, seq, &event, now).await?;
                conversations::touch(&mut tx, conversation_id, now).await?;
                if answer.submit && !has_newer {
                    submitted = context
                        .tickets
                        .submit_collecting(&mut tx, conversation_id, ActorKind::Ai)
                        .await?;
                }
            }
            Err(code) => {
                events::append(&mut tx, conversation_id, &failure_event(generation, code), now).await?;
            }
        }
        // Done before the next turn is queued, as only one may be queued or running.
        job.finish(&mut tx, now).await?;
        if has_newer {
            self.queue_generation(&mut tx, conversation_id).await?;
        }
        tx.commit().await?;
        if let Some(event) = &submitted {
            context.tickets.committed(event);
        }
        context.hub.committed(conversation_id);
        Ok(())
    }

    /// Marks a generation as failed when its job ran out of attempts.
    pub(crate) async fn give_up(&self, conversation_id: &str) -> Result<(), AppError> {
        let context = &self.context;
        let mut tx = context.db.begin_write().await?;
        let latest = generations::latest(&mut *tx, conversation_id).await?;
        let Some(latest) = latest.filter(generations::GenerationRow::is_active) else {
            return Ok(());
        };
        let now = context.clock.now();
        generations::finish(&mut tx, &latest.id, Some(FailureCode::Interrupted), now).await?;
        let event = failure_event(&latest.reference(), FailureCode::Interrupted);
        events::append(&mut tx, conversation_id, &event, now).await?;
        tx.commit().await?;
        context.hub.committed(conversation_id);
        Ok(())
    }
}
