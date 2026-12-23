//! Graph compiler, scheduler, voice allocator, swap/crossfade, quality tiers (brief section 7).
//! v1 milestone in progress.

pub mod compile;
pub mod facetap;
pub mod ftz;
pub mod golden;
pub mod graph;
pub mod keyboard;
mod kit;
pub mod morph;
pub mod patch_engine;
pub mod probe;
pub mod runtime;
pub mod sound_ref;
pub mod swap;
#[cfg(feature = "av")]
mod telemetry;
pub mod timeline;
pub mod voice_allocator;
