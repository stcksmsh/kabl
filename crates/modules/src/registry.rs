//! Module registry: `kind` string (`ModuleState.kind` in `kabl-core`'s `PatchState`, `ModuleInfo.
//! kind` here) -> a fresh `Module` instance, and the full list of known `ModuleInfo`s. This is
//! what the compiler needs to turn a patch's `AddModule { kind, .. }` ops into real modules, and
//! what a catalog UI (not built) will eventually read to show what's available.
//!
//! Was flagged as a gap in docs/STATUS.md ("no module registry/catalog struct... will matter
//! once the UI needs to enumerate everything, or the compiler needs to construct modules from
//! kind strings") — the compiler is exactly that first real need.
//!
//! A `match` over the known kinds, not a `HashMap`/`inventory`-style dynamic registration: brief
//! section 4.1's foundational decision 5 ("one module interface for built-in, composite and
//! code modules") means composites/code modules (v4+) will need a different registration story
//! anyway (they're not compiled into the binary as a fixed list) — building a fancier mechanism
//! now for a handful of statically-known kinds would be solving a problem the v4 milestone hasn't defined
//! yet. `create` returning `Option` (not panicking on an unknown kind) is deliberate: a
//! `PatchState` loaded from an old or foreign `.kabl` file naming a kind this binary doesn't
//! know is expected to happen eventually (missing pedal, older schema), not a bug to crash on.

use crate::builtins::{
    Arp, Attenuverter, Comparator, Crossfade, Logic, Pan, Quantizer, Random, SampleHold, Slew,
    ARP_INFO, ATTENUVERTER_INFO, COMPARATOR_INFO, CROSSFADE_INFO, LOGIC_INFO, PAN_INFO,
    QUANTIZER_INFO, RANDOM_INFO, SAMPLE_HOLD_INFO, SLEW_INFO,
};
use crate::builtins::{AudioIn, Vocoder, AUDIO_IN_INFO, VOCODER_INFO};
use crate::builtins::{
    Bitcrusher, Compressor, Eq, FilterComb, FilterFormant, Flanger, Limiter, Phaser,
    BITCRUSHER_INFO, COMPRESSOR_INFO, EQ_INFO, FILTER_COMB_INFO, FILTER_FORMANT_INFO, FLANGER_INFO,
    LIMITER_INFO, PHASER_INFO,
};
use crate::builtins::{
    Chorus, Cues, Drive, FilterLadder, Macro, Noise, CHORUS_INFO, CUES_INFO, DRIVE_INFO,
    FILTER_LADDER_INFO, MACRO_INFO, NOISE_INFO,
};
use crate::builtins::{
    Clap, DrumGrid, DrumPad, Hat, Kick, MidiNote, Snare, Tom, CLAP_INFO, DRUM_GRID_INFO,
    DRUM_PAD_INFO, HAT_INFO, KICK_INFO, MIDI_NOTE_INFO, SNARE_INFO, TOM_INFO,
};
use crate::builtins::{
    Clock, ClockDiv, Delay, Out, Reverb, Seq, CLOCK_DIV_INFO, CLOCK_INFO, DELAY_INFO, OUT_INFO,
    REVERB_INFO, SEQ_INFO,
};
use crate::builtins::{Cowbell, Shaker, COWBELL_INFO, SHAKER_INFO};
use crate::builtins::{Cymbal, Ride, CYMBAL_INFO, RIDE_INFO};
use crate::builtins::{
    EnvAdsr, FilterSvf, Gain, Lfo, MidiIn, Mixer, OscVa, RingMod, Vca, ENV_ADSR_INFO,
    FILTER_SVF_INFO, GAIN_INFO, LFO_INFO, MIDI_IN_INFO, MIXER_INFO, OSC_VA_INFO, RINGMOD_INFO,
    VCA_INFO,
};
use crate::builtins::{Join, Split, Tempo, JOIN_INFO, SPLIT_INFO, TEMPO_INFO};
use crate::builtins::{
    KitStrip, KitStub, KitSum, KIT_INFO, KIT_SLOT_INFO, KIT_STRIP_INFO, KIT_SUM_INFO,
};
use crate::builtins::{OscFm, OscFm6, OscWt, OSC_FM6_INFO, OSC_FM_INFO, OSC_WT_INFO};
use crate::builtins::{Rim, Snap, RIM_INFO, SNAP_INFO};
use crate::builtins::{Shape, SoundPitch, SoundStub, SHAPE_INFO, SOUND_INFO, SOUND_PITCH_INFO};
use crate::module::Module;
use crate::ModuleInfo;

/// Every kind this binary can construct, matching brief section 8's v1 table.
pub const KNOWN_KINDS: &[&str] = &[
    "osc.va",
    "filter.svf",
    "env.adsr",
    "lfo",
    "vca",
    "ringmod",
    "mixer",
    "out",
    "midi.in",
    "clock",
    "seq",
    "clock.div",
    "delay",
    "reverb",
    "gain",
    "macro",
    "cues",
    "noise",
    "filter.ladder",
    "chorus",
    "drive",
    "osc.fm",
    "osc.wt",
    "osc.fm6",
    "arp",
    "attenuverter",
    "comparator",
    "crossfade",
    "logic",
    "pan",
    "quantizer",
    "random",
    "sample.hold",
    "slew",
    "phaser",
    "flanger",
    "compressor",
    "eq",
    "limiter",
    "bitcrusher",
    "filter.comb",
    "filter.formant",
    "vocoder",
    "audio.in",
    "drum.kick",
    "drum.snare",
    "drum.rim",
    "drum.snap",
    "drum.clap",
    "drum.hat",
    "drum.cymbal",
    "drum.ride",
    "drum.tom",
    "drum.shaker",
    "drum.cowbell",
    "midi.note",
    "drum.grid",
    "split",
    "join",
    "tempo",
];

/// Builds a fresh instance of `kind`: a built-in, else the latest registered code module.
pub fn create(kind: &str) -> Option<Box<dyn Module>> {
    create_in(&crate::code::CodeScope::default(), kind)
}

/// [`create`] for the song `scope` describes: a code module resolves to the exact blob the song
/// embeds, whatever other songs in this process run.
pub fn create_in(scope: &crate::code::CodeScope, kind: &str) -> Option<Box<dyn Module>> {
    Some(match kind {
        "osc.va" => Box::new(OscVa::new()),
        "filter.svf" => Box::new(FilterSvf::new()),
        "env.adsr" => Box::new(EnvAdsr::new()),
        "lfo" => Box::new(Lfo::new()),
        "vca" => Box::new(Vca::new()),
        "ringmod" => Box::new(RingMod::new()),
        "mixer" => Box::new(Mixer::new()),
        "out" => Box::new(Out::new()),
        "midi.in" => Box::new(MidiIn::new()),
        "clock" => Box::new(Clock::new()),
        "seq" => Box::new(Seq::new()),
        "clock.div" => Box::new(ClockDiv::new()),
        "delay" => Box::new(Delay::new()),
        "reverb" => Box::new(Reverb::new()),
        "gain" => Box::new(Gain::new()),
        "macro" => Box::new(Macro::new()),
        "cues" => Box::new(Cues),
        "split" => Box::new(Split::new()),
        "join" => Box::new(Join::new()),
        "noise" => Box::new(Noise::new()),
        "filter.ladder" => Box::new(FilterLadder::new()),
        "chorus" => Box::new(Chorus::new()),
        "drive" => Box::new(Drive::new()),
        "osc.fm" => Box::new(OscFm::new()),
        "osc.wt" => Box::new(OscWt::new()),
        "osc.fm6" => Box::new(OscFm6::new()),
        "arp" => Box::new(Arp::new()),
        "attenuverter" => Box::new(Attenuverter::new()),
        "comparator" => Box::new(Comparator::new()),
        "crossfade" => Box::new(Crossfade::new()),
        "logic" => Box::new(Logic::new()),
        "pan" => Box::new(Pan::new()),
        "quantizer" => Box::new(Quantizer::new()),
        "random" => Box::new(Random::new()),
        "sample.hold" => Box::new(SampleHold::new()),
        "slew" => Box::new(Slew::new()),
        "phaser" => Box::new(Phaser::new()),
        "flanger" => Box::new(Flanger::new()),
        "compressor" => Box::new(Compressor::new()),
        "eq" => Box::new(Eq::new()),
        "limiter" => Box::new(Limiter::new()),
        "bitcrusher" => Box::new(Bitcrusher::new()),
        "filter.comb" => Box::new(FilterComb::new()),
        "filter.formant" => Box::new(FilterFormant::new()),
        "vocoder" => Box::new(Vocoder::new()),
        "audio.in" => Box::new(AudioIn::new()),
        "drum.kick" => Box::new(Kick::new()),
        "drum.snare" => Box::new(Snare::new()),
        "drum.rim" => Box::new(Rim::new()),
        "drum.snap" => Box::new(Snap::new()),
        "drum.clap" => Box::new(Clap::new()),
        "drum.hat" => Box::new(Hat::new()),
        "drum.cymbal" => Box::new(Cymbal::new()),
        "drum.ride" => Box::new(Ride::new()),
        "drum.tom" => Box::new(Tom::new()),
        "drum.shaker" => Box::new(Shaker::new()),
        "drum.cowbell" => Box::new(Cowbell::new()),
        "midi.note" => Box::new(MidiNote::new()),
        "drum.grid" => Box::new(DrumGrid::new()),
        "tempo" => Box::new(Tempo::default()),
        // Not in the catalog yet: it has no face in the rack.
        "drum.pad" => Box::new(DrumPad::new()),
        // Not catalog kinds: see `builtins::shape` and `builtins::sound`.
        "shape" => Box::new(Shape::new()),
        "sound" => Box::new(SoundStub),
        "sound.pitch" => Box::new(SoundPitch),
        // Not catalog kinds: see `builtins::kit`.
        "kit" => Box::new(KitStub::kit()),
        "kit.slot" => Box::new(KitStub::slot()),
        "kit.strip" => Box::new(KitStrip::new()),
        "kit.sum" => Box::new(KitSum),
        _ => return crate::code::create_in(scope, kind),
    })
}

/// `ModuleInfo` for every known kind, in the same order as `KNOWN_KINDS` — what a catalog UI
/// (not built) would enumerate.
static ALL_INFOS: &[&ModuleInfo] = &[
    &OSC_VA_INFO,
    &FILTER_SVF_INFO,
    &ENV_ADSR_INFO,
    &LFO_INFO,
    &VCA_INFO,
    &RINGMOD_INFO,
    &MIXER_INFO,
    &OUT_INFO,
    &MIDI_IN_INFO,
    &CLOCK_INFO,
    &SEQ_INFO,
    &CLOCK_DIV_INFO,
    &DELAY_INFO,
    &REVERB_INFO,
    &GAIN_INFO,
    &MACRO_INFO,
    &CUES_INFO,
    &NOISE_INFO,
    &FILTER_LADDER_INFO,
    &CHORUS_INFO,
    &DRIVE_INFO,
    &OSC_FM_INFO,
    &OSC_WT_INFO,
    &OSC_FM6_INFO,
    &ARP_INFO,
    &ATTENUVERTER_INFO,
    &COMPARATOR_INFO,
    &CROSSFADE_INFO,
    &LOGIC_INFO,
    &PAN_INFO,
    &QUANTIZER_INFO,
    &RANDOM_INFO,
    &SAMPLE_HOLD_INFO,
    &SLEW_INFO,
    &PHASER_INFO,
    &FLANGER_INFO,
    &COMPRESSOR_INFO,
    &EQ_INFO,
    &LIMITER_INFO,
    &BITCRUSHER_INFO,
    &FILTER_COMB_INFO,
    &FILTER_FORMANT_INFO,
    &VOCODER_INFO,
    &AUDIO_IN_INFO,
    &KICK_INFO,
    &SNARE_INFO,
    &RIM_INFO,
    &SNAP_INFO,
    &CLAP_INFO,
    &HAT_INFO,
    &CYMBAL_INFO,
    &RIDE_INFO,
    &TOM_INFO,
    &SHAKER_INFO,
    &COWBELL_INFO,
    &MIDI_NOTE_INFO,
    &DRUM_GRID_INFO,
    &SPLIT_INFO,
    &JOIN_INFO,
    &TEMPO_INFO,
];

pub fn all_infos() -> &'static [&'static ModuleInfo] {
    ALL_INFOS
}

/// Metadata for one kind, or `None` if unknown — for looking up ports/params without building an
/// instance (e.g. to validate a patch op before applying it).
pub fn info_for(kind: &str) -> Option<&'static ModuleInfo> {
    info_for_in(&crate::code::CodeScope::default(), kind)
}

/// [`info_for`] for the song `scope` describes.
pub fn info_for_in(scope: &crate::code::CodeScope, kind: &str) -> Option<&'static ModuleInfo> {
    all_infos()
        .iter()
        .copied()
        .find(|info| info.kind == kind)
        .or_else(|| {
            [
                &SHAPE_INFO,
                &SOUND_INFO,
                &SOUND_PITCH_INFO,
                &DRUM_PAD_INFO,
                &KIT_INFO,
                &KIT_SLOT_INFO,
                &KIT_STRIP_INFO,
                &KIT_SUM_INFO,
            ]
            .into_iter()
            .find(|i| i.kind == kind)
        })
        .or_else(|| crate::code::info_for_in(scope, kind))
}
