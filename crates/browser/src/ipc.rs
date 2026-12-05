//! Process message names for the privileged Deck bridge.

/// Renderer to browser: request ID, command, JSON argument object.
pub const MSG_INVOKE: &str = "nb.invoke";
/// Browser to renderer: request ID, success flag, JSON reply.
pub const MSG_REPLY: &str = "nb.reply";
/// Browser to renderer: event name and JSON payload.
pub const MSG_EVENT: &str = "nb.event";
