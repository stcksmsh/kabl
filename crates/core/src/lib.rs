//! Patch model: op log, state, replay, undo, file format. No audio deps — see brief section 5.

pub mod cli;
pub mod composite;
pub mod embedded;
pub mod format;
pub mod fsutil;
mod log;
mod op;
pub mod planes;
pub mod sound_ref;
mod state;
pub mod table;

pub use format::{load, save, FormatError, CURRENT_SCHEMA_VERSION};
pub use log::{PatchLog, CHECKPOINT_EVERY, COALESCE_WINDOW_MS};
pub use op::{CableId, Entry, ModuleId, Op, ParamTarget, PortRef, Source, Vec2};
pub use state::{CableState, ModuleState, PatchState, MAX_MODULE_PARAMS};

pub use composite::{Composite, CompositeId, Definition, Exposure, Snapshot};
pub use sound_ref::SoundRef;
pub use table::Table;

pub mod panel;
