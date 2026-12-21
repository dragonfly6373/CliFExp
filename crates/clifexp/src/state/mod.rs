//! Core application state types and pure `update()` transition engine.

#![allow(dead_code, unused_imports)]
#![deny(missing_docs)]

mod clock;
mod req;
mod types;
mod update;

pub use crate::event::{AppEvent, Effect};
pub use clock::{Clock, FakeClock, SystemClock};
pub use req::{ReqId, ReqSlot};
pub use types::{
    AppState, CliMode, CliState, Config, ConfirmAction, ConfirmState, DocTabState, ExplorerState, Focus,
    INFO_MESSAGE_TTL, ImageModalState, MessageLevel, Overlay, StatusLine, StatusMessage, Tab, TabId, TabKind,
    TabSet,
};
pub use update::update;
