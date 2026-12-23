//! Built-in `Module` implementations (brief section 8's v1 table). All 9 named entries have a
//! `Module` impl now; two are intentionally partial — see their own doc comments:
//! - `osc.va`: saw waveform only, no hard sync.
//! - `lfo`: all 5 waveforms, no sync (brief itself defers "sync" — no clock exists yet, v3).

/// The `Module` methods that are the same for every module that keeps its sample rate in a
/// `sample_rate` field: `as_any`, `as_any_mut`, `info` and a `prepare` that stores the rate.
macro_rules! module_sample_rate_basics {
    ($info:expr) => {
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
            self
        }

        fn info(&self) -> &'static $crate::info::ModuleInfo {
            &$info
        }

        fn prepare(
            &mut self,
            sample_rate: f32,
            _max_block: usize,
            _quality: &$crate::module::QualityConfig,
        ) {
            self.sample_rate = sample_rate;
        }
    };
}

mod arp;
mod attenuverter;
mod audio_in;
mod bitcrusher;
mod chorus;
mod clock;
mod clock_div;
mod compressor;
mod crossfade;
mod cues;
mod delay;
mod drive;
mod drum_cymbals;
mod drum_grid;
mod drum_pad;
mod drum_rim_snap;
mod drum_voice;
mod drums;
mod env_adsr;
mod eq;
mod filter_comb;
mod filter_formant;
mod filter_ladder;
mod filter_svf;
mod flanger;
mod fx;
mod gain;
mod kit;
mod lfo;
mod limiter;
mod logic;
mod macros;
mod midi_in;
mod midi_note;
mod mixer;
mod noise;
mod osc_fm;
mod osc_fm6;
mod osc_va;
mod osc_wt;
mod out;
mod percussion;
mod phaser;
mod quantizer;
mod random;
mod reverb;
mod ringmod;
mod sample_hold;
pub mod seq;
mod shape;
mod slew;
mod sound;
mod tempo;
mod vca;
mod vocoder;
mod wiring;

pub use arp::{Arp, ARP_INFO, MAX_NOTES};
pub use attenuverter::{Attenuverter, ATTENUVERTER_INFO};
pub use audio_in::{AudioIn, AUDIO_IN_INFO};
pub use bitcrusher::{Bitcrusher, BITCRUSHER_INFO};
pub use chorus::{Chorus, CHORUS_INFO};
pub use clock::{Clock, Transport, CLOCK_INFO};
pub use clock_div::{ClockDiv, CLOCK_DIV_INFO};
pub use compressor::{reduction as compressor_reduction, Compressor, COMPRESSOR_INFO};
pub use crossfade::{Crossfade, Pan, CROSSFADE_INFO, PAN_INFO};
pub use cues::{Cues, CUES, CUES_INFO};
pub use delay::{Delay, DelayLock, DELAY_INFO};
pub use drive::{drive_g, Drive, DRIVE_INFO};
pub use drum_cymbals::{Cymbal, Ride, CYMBAL_HZ, CYMBAL_INFO, RIDE_HZ, RIDE_INFO};
pub use drum_grid::{
    cell_index, code_in, len_index, levels, make_code, pattern_index, with_code, DrumGrid, CHANCE,
    DRUM_GRID_INFO, PATTERN_NAMES, ROWS as GRID_ROWS, ROW_NAMES as GRID_ROW_NAMES,
    STEPS as GRID_STEPS, VELOCITY,
};
pub use drum_pad::{DrumPad, DRUM_PAD_INFO};
pub use drum_rim_snap::{Rim, Snap, RIM_INFO, SNAP_INFO};
pub use drums::{
    clap_curve, hat_corner_hz, snare_decays, thump_curve, Clap, Hat, Kick, Snare, Tom, CLAP_INFO,
    HAT_INFO, KICK_INFO, SNARE_INFO, TOM_INFO,
};
pub use env_adsr::{EnvAdsr, ENV_ADSR_INFO};
pub use eq::{band_response_db, Eq, EQ_INFO};
pub use filter_comb::{FilterComb, FILTER_COMB_INFO};
pub use filter_formant::{formant_bands, FilterFormant, FILTER_FORMANT_INFO};
pub use filter_ladder::{FilterLadder, FILTER_LADDER_INFO};
pub use filter_svf::{FilterSvf, FILTER_SVF_INFO};
pub use flanger::{Flanger, FLANGER_INFO};
pub use gain::{db_to_gain, Gain, GAIN_INFO};
pub use kit::{
    KitStrip, KitStub, KitSum, KIT_INFO, KIT_SLOTS, KIT_SLOT_INFO, KIT_STRIP_INFO, KIT_SUM_INFO,
    SLOT_PARAMS,
};
pub use lfo::{Lfo, LfoSync, LFO_INFO, SYNC_LABELS, SYNC_TICKS};
pub use limiter::{Limiter, LIMITER_INFO};
pub use logic::{Comparator, Logic, COMPARATOR_INFO, LOGIC_INFO};
pub use macros::{Macro, MACROS, MACRO_INFO};
pub use midi_in::{Change, KeySettings, MidiIn, MIDI_IN_INFO};
pub use midi_note::{MidiNote, MIDI_NOTE_INFO};
pub use mixer::{Mixer, MIXER_INFO};
pub use noise::{Noise, NOISE_INFO};
pub use osc_fm::{OscFm, FEEDBACK_MAX_RAD, OSC_FM_INFO, RATIO_LABELS};
pub use osc_fm6::{OscFm6, ALGORITHMS, ALGORITHM_LABELS, FEEDBACK_RAD, MOD_RAD, OPS, OSC_FM6_INFO};
pub use osc_va::{OscVa, OSC_VA_INFO};
pub use osc_wt::{OscWt, OSC_WT_INFO};
pub use out::{Out, OUT_INFO};
pub use percussion::{shaker_curve, Cowbell, Shaker, COWBELL_INFO, SHAKER_INFO};
pub use phaser::{Phaser, PHASER_INFO};
pub use quantizer::{snap, Quantizer, QUANTIZER_INFO, SCALE_LABELS};
pub use random::{Random, BIPOLAR_LABELS, RANDOM_INFO};
pub use reverb::{Reverb, REVERB_INFO};
pub use ringmod::{RingMod, RINGMOD_INFO};
pub use sample_hold::{SampleHold, MODE_LABELS as HOLD_MODE_LABELS, SAMPLE_HOLD_INFO};
pub use seq::{Direction, Seq, SEQ_INFO};
pub use shape::{Shape, SHAPE_INFO};
pub use slew::{Slew, MODE_LABELS as SLEW_MODE_LABELS, SLEW_INFO};
pub use sound::{SoundPitch, SoundStub, SOUND_INFO, SOUND_PITCH_INFO};
pub use tempo::{Tempo, DEFAULT_BPM as TEMPO_DEFAULT_BPM, TEMPO_INFO};
pub use vca::{Vca, VCA_INFO};
pub use vocoder::{band_centers, Vocoder, MAX_BANDS, VOCODER_INFO};
pub use wiring::{Join, Split, JOIN_INFO, SPLIT_INFO};
