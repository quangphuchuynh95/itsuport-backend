//! Wire shapes: the WebSocket protocol and the REST views.

mod commands;
mod events;
mod views;

pub use commands::{ClientCommand, ClientFrame, MessageSend, TicketAction, command_permissions};
pub use events::{
    Ack, FailureCode, GenerationFailed, GenerationRef, MessageDelta, ServerEvent, ServerFrame, SessionReady,
    TicketEvent,
};
pub use views::{Conversation, ConversationCreated, Message, MessageRole, NewConversation, Question};
