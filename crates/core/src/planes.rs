//! The two planes of a piece: sound and picture. A `picture.*` kind and a `picture.*` socket
//! belong to the picture plane; `shape` stands in both. V1 has neither, so whatever holds one is
//! saved with a number V1 refuses.

use crate::{Op, PatchState, PortRef};

/// Picture kinds and picture sockets start with this. `kabl_modules::code::PICTURE_PREFIX` is the
/// same text (that crate does not know this one); `kabl-ui`'s `shape_listed` test keeps them equal.
pub const PICTURE_PREFIX: &str = "picture.";

/// The format number of a piece, a plugin state or a box package that holds something of V2. V1
/// counts up from below in each of the three; 100 leaves it room to go on.
pub const V2_SCHEMA_VERSION: u32 = 100;

/// Whether only V2 knows modules of `kind`.
pub fn is_v2_kind(kind: &str) -> bool {
    kind == "shape" || kind.starts_with(PICTURE_PREFIX)
}

fn is_picture_socket(end: &PortRef) -> bool {
    matches!(end, PortRef::Module { port, .. } if port.starts_with(PICTURE_PREFIX))
}

/// Whether `patch` holds a module or a wire that only V2 knows.
pub fn needs_v2(patch: &PatchState) -> bool {
    patch.modules.values().any(|m| is_v2_kind(&m.kind))
        || patch
            .cables
            .values()
            .any(|c| is_picture_socket(&c.from) || is_picture_socket(&c.to))
}

/// Whether `op` adds a module or a wire that only V2 knows.
pub fn op_needs_v2(op: &Op) -> bool {
    match op {
        Op::AddModule { kind, .. } => is_v2_kind(kind),
        Op::Connect { from, to, .. } => is_picture_socket(from) || is_picture_socket(to),
        Op::Group { ops } => ops.iter().any(op_needs_v2),
        _ => false,
    }
}
