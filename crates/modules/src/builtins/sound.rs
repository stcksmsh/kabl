//! `sound`: a reference to a Sound (`kabl_core::sound_ref`). The engine expands the referenced
//! Sound's modules in its place before compiling (`kabl_engine::sound_ref::expand`). This
//! module itself only zero-fills its output: a reference that is not linked (missing or
//! unsupported Sound) is silent, and after an expansion it is left unconnected.
//!
//! Not in the catalog (`registry::KNOWN_KINDS`): a part gets one by choosing a Sound, not from
//! the module list.

use crate::info::{Category, ModuleInfo, PortDirection, PortInfo, PortType, QualitySupport, Rate};
use crate::io::ProcessIo;
use crate::module::{Module, QualityConfig};

const PORTS: &[PortInfo] = &[
    PortInfo {
        name: "gate",
        port_type: PortType::Gate,
        direction: PortDirection::Input,
        width: 1,
    },
    PortInfo {
        name: "pitch",
        port_type: PortType::Pitch,
        direction: PortDirection::Input,
        width: 1,
    },
    PortInfo {
        name: "velocity",
        port_type: PortType::UnipolarCv,
        direction: PortDirection::Input,
        width: 1,
    },
    PortInfo {
        name: "out",
        port_type: PortType::Audio,
        direction: PortDirection::Output,
        width: 2,
    },
];

pub static SOUND_INFO: ModuleInfo = ModuleInfo {
    kind: "sound",
    name: "Sound",
    category: Category::Source,
    rate: Rate::Global,
    explain: "Plays a Sound from the library. Cable gate and pitch to sequence it; otherwise \
              the keyboard plays it.",
    lesson: None,
    requires: &[],
    ports: PORTS,
    params: &[],
    quality: QualitySupport {
        oversampling: false,
        anti_aliasing: false,
        interpolation: false,
    },
    skin: None,
    width_units: 6,
    advanced: &[],
};

/// What a `sound` module runs as: silence on `out`.
#[derive(Default)]
pub struct SoundStub;

impl Module for SoundStub {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn info(&self) -> &'static ModuleInfo {
        &SOUND_INFO
    }

    fn prepare(&mut self, _sample_rate: f32, _max_block: usize, _quality: &QualityConfig) {}

    fn process(&mut self, io: &mut ProcessIo) {
        let n = io.block_len();
        for ch in 0..2 {
            io.output(ch)[..n].fill(0.0);
        }
    }

    fn reset(&mut self) {}
}
