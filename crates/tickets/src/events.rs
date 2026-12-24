use crate::dto::TicketStatus;

/// A ticket was created or changed, by anyone.
#[derive(Debug, Clone)]
pub struct TicketChanged {
    pub ticket_id: String,
    pub reference: String,
    pub conversation_id: String,
    pub revision: i64,
    pub status: TicketStatus,
    pub created: bool,
    /// Names of the changed fields; `status` and `resolution_outcome` among them.
    pub changed_fields: Vec<String>,
}
