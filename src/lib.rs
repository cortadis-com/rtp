//! The round table protocol: IDs, the message envelope and content, room events, socket
//! frames, and the lead and trust rules as pure functions. No I/O, and nothing specific
//! to one server.

pub mod block_state;
pub mod content;
pub mod contract;
pub mod envelope;
pub mod errors;
pub mod events;
pub mod frames;
pub mod ids;
pub mod invisible;
pub mod leads;
pub mod machine;
pub mod mentions;
pub mod quarantine;
pub mod room;
pub mod trust;
pub mod turns;

pub use block_state::BlockState;
pub use content::{
    Action, BLOCK_KINDS, Block, Content, FORMAT_VERSION, FormatError, MessageDraft, UnknownBlock,
};
pub use envelope::{
    ApprovalDecision, ApprovalState, Envelope, MessageState, MessageType, SessionLink, Trust,
};
pub use events::{EventRecord, MessageEdit, RoomEvent};
pub use ids::{
    AgentId, ApiKeyId, AppId, ArtifactId, EventId, FactId, FileId, IdError, MachineId, MailId,
    MessageId, OrgId, PersonId, Principal, RequestId, RoomId, SessionId, TaskId, TokenId,
};
pub use mentions::parse_mentions;
pub use quarantine::{Extract, Intent, Quarantine, QuarantineStatus};
pub use room::{Role, TurnMode};
pub use trust::TrustTier;
pub use turns::Thread;
