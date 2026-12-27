//! Versioned complete sound state: graph, parameter bases, routing and labels, never keys or
//! device/session machinery. Built-ins have no external audio/code dependencies in D07.
use kabl_core::planes::V2_SCHEMA_VERSION;
use kabl_core::PatchState;
use serde::{Deserialize, Serialize};

// Keep the D07 patch bound unchanged; reserve bounded space for the new envelope.
/// Embedded custom-module code (binary, before hex): every blob, reference and kept setting.
pub const MAX_CODE_BYTES: usize = 8 * 1024 * 1024;
/// Room for the envelope beside the patch: `SLOTS` lanes bound to targets with the longest
/// kind and param a state may name (`MAX_TARGET_KIND`, `MAX_TARGET_PARAM`) and the longest
/// values, about 300 KiB (`envelope_tests`), with room to spare.
const ENVELOPE_BYTES: usize = 384 * 1024;
/// The longest module kind a patch may hold, and so a lane target may name.
const MAX_TARGET_KIND: usize = 64;
/// The longest param key a module may hold, and so a lane target may name. A code module
/// may not declare a param name that long (`kabl_modules::code::MAX_PARAM_NAME`); a target
/// over it still gets no slot (`automation::candidates`).
pub(crate) const MAX_TARGET_PARAM: usize = 128;
// A control's custom DAW name is held to the same cap as the param name a slot may carry.
const _: () = assert!(kabl_ui::daw_name::MAX == MAX_TARGET_PARAM);
// A code module param's longest stored key, its face order rank, fits the same cap.
const _: () = assert!(
    kabl_modules::code::MAX_PARAM_NAME + kabl_ui::rack::FACE_ORDER_PREFIX.len() <= MAX_TARGET_PARAM
);
pub const MAX_STATE_BYTES: usize = 2 * 1024 * 1024 + ENVELOPE_BYTES + 2 * MAX_CODE_BYTES;
const MAX_PATCH_BYTES: usize = 2 * 1024 * 1024 - 1024;
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SoundState {
    pub version: u32,
    pub patch: PatchState,
    pub output_gain: f32,
    #[serde(
        default = "crate::automation::per_slot_serde::empty",
        with = "crate::automation::per_slot_serde"
    )]
    pub lanes: crate::automation::Lanes,
    #[serde(
        default = "crate::automation::per_slot_serde::empty",
        with = "crate::automation::per_slot_serde"
    )]
    pub slot_values: crate::automation::PerSlot<f32>,
    /// Which target categories fill slots and are shown to the host. Absent in states from
    /// before the setting: loading derives it from the lanes (`Expose::covering`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expose: Option<crate::automation::Expose>,
    #[serde(default)]
    pub host_clock: bool,
    /// Version 6: the custom-module code the patch uses and its module settings, as the
    /// lower-case hex of `Embedded::to_bytes`. Absent when the patch has no code modules.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}
/// The lowest version that holds `patch`: 100 when V1 does not know something in it, else 6 with
/// embedded code, else 5 (stereo ports `in` and `out`; older builds do not know them).
pub fn version_for(patch: &PatchState, code: bool) -> u32 {
    if kabl_core::planes::needs_v2(patch) {
        V2_SCHEMA_VERSION
    } else if code {
        6
    } else {
        5
    }
}
/// Lower-case hex of `code` for the state.
pub fn encode_code(code: &kabl_core::embedded::Embedded) -> String {
    use std::fmt::Write;
    code.to_bytes().iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}
impl SoundState {
    /// The embedded code of a version 6 state, parsed and hash-checked.
    pub fn embedded(&self) -> Result<Option<kabl_core::embedded::Embedded>, String> {
        let Some(hex) = &self.code else {
            return Ok(None);
        };
        if hex.len() > 2 * MAX_CODE_BYTES || hex.len() % 2 != 0 {
            return Err("Code section size".into());
        }
        let bytes = (0..hex.len())
            .step_by(2)
            .map(|i| {
                hex.get(i..i + 2)
                    .and_then(|h| u8::from_str_radix(h, 16).ok())
            })
            .collect::<Option<Vec<u8>>>()
            .ok_or("Code section is not hex")?;
        kabl_core::embedded::Embedded::from_bytes(&bytes).map(Some)
    }
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.is_empty() || bytes.len() > MAX_STATE_BYTES {
            return Err("State size limit".into());
        }
        let mut state: Self = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        // A lane bound to a param name over the cap (a code module may declare one) is
        // dropped rather than refusing the state; its slot stays retired so a host envelope
        // on it never moves another control.
        for lane in state.lanes.iter_mut() {
            if lane
                .target
                .as_ref()
                .is_some_and(|t| t.param.len() > MAX_TARGET_PARAM)
            {
                *lane = crate::automation::Lane {
                    target: None,
                    retired: true,
                };
            }
        }
        // A state with embedded code is checked by `load` against its own code scope.
        if state.code.is_none() {
            state.validate()?;
        }
        Ok(state)
    }
    pub fn validate(&self) -> Result<(), String> {
        self.validate_in(&kabl_modules::code::CodeScope::default())
    }
    /// [`SoundState::validate`] against the code the state's own scope names, so a composite
    /// exposing a custom module's port, and a lane on a custom module's param, validate against
    /// the blob the state embeds and not whatever another song registered under that kind.
    pub fn validate_in(&self, scope: &kabl_modules::code::CodeScope) -> Result<(), String> {
        self.validate_envelope()?;
        for target in self.lanes.iter().filter_map(|l| l.target.as_ref()) {
            if crate::automation::resolve_in(&self.patch, scope, target).is_none() {
                return Err("Invalid automation mapping".into());
            }
        }
        validate_patch_in(&self.patch, scope)
    }
    /// Everything but what needs the code scope (the patch, and the params of a lane on a code
    /// module): version, gain, lanes and the code section's size. `load` runs it before
    /// registering any code.
    pub fn validate_envelope(&self) -> Result<(), String> {
        if self.version < 5 {
            return Err(
                "Sound state made by an older kabl development build; not supported".into(),
            );
        }
        if self.version > 6 && self.version != V2_SCHEMA_VERSION {
            return Err(format!(
                "Sound state made with a newer kabl (version {}); update kabl to open it",
                self.version
            ));
        }
        if !self.output_gain.is_finite() || !(0.0..=1.0).contains(&self.output_gain) {
            return Err("Invalid output gain".into());
        }
        // The cap a load enforces: a state this build saves must be one it can reload.
        if self
            .code
            .as_ref()
            .is_some_and(|c| c.len() > 2 * MAX_CODE_BYTES)
        {
            return Err("Code section size".into());
        }
        if self.code.is_some() && self.version < 6 {
            return Err("Code state requires version 6".into());
        }
        let mut seen = std::collections::HashSet::new();
        for (i, lane) in self.lanes.iter().enumerate() {
            if !self.slot_values[i].is_finite() || !(0.0..=1.0).contains(&self.slot_values[i]) {
                return Err("Invalid automation value".into());
            }
            if let Some(target) = &lane.target {
                if lane.retired
                    || target.kind.len() > MAX_TARGET_KIND
                    || target.param.len() > MAX_TARGET_PARAM
                    || !seen.insert((target.module, &target.param))
                    || !resolves_without_code(&self.patch, target)
                {
                    return Err("Invalid automation mapping".into());
                }
            }
        }
        Ok(())
    }
}
/// Whether `target` can resolve as far as is known before any code is registered: its module is
/// in the patch with its kind, and a built-in's param resolves (a built-in is the same in every
/// scope). A code module's params are checked against the state's own scope once its code is.
fn resolves_without_code(patch: &PatchState, target: &crate::automation::Target) -> bool {
    let builtin = kabl_modules::registry::all_infos()
        .iter()
        .any(|i| i.kind == target.kind);
    patch
        .modules
        .get(&target.module)
        .is_some_and(|m| m.kind == target.kind)
        && (!builtin || crate::automation::resolve_in(patch, &Default::default(), target).is_some())
}
/// Validates the patch against the code the instance's own scope names.
pub fn validate_patch_in(
    p: &PatchState,
    scope: &kabl_modules::code::CodeScope,
) -> Result<(), String> {
    kabl_engine::compile::validate_composites_scoped(p, scope)?;
    kabl_ui::panels::validate(p)?;
    if p.modules.len() > 128 || p.cables.len() > 512 || p.labels.len() > 128 {
        return Err("Patch graph limit".into());
    }
    // The editor reserves the successor when seeding IDs. Reject overflow before any mutation.
    if p.modules
        .keys()
        .chain(p.cables.keys())
        .any(|&id| id == u64::MAX)
        || p.labels.keys().any(|id| !p.modules.contains_key(id))
    {
        return Err("Invalid patch identity".into());
    }
    let effects = p
        .modules
        .values()
        .filter(|m| matches!(m.kind.as_str(), "delay" | "reverb" | "chorus"))
        .count();
    if effects > 8 {
        return Err("Patch effect limit (8)".into());
    }
    for m in p.modules.values() {
        if m.kind.len() > MAX_TARGET_KIND
            || m.params.len() > kabl_core::MAX_MODULE_PARAMS
            || !m.pos.x.is_finite()
            || !m.pos.y.is_finite()
            || m.params
                .iter()
                .any(|(k, v)| k.len() > MAX_TARGET_PARAM || !v.is_finite())
        {
            return Err("Invalid module data".into());
        }
    }
    for c in p.cables.values() {
        if c.params.len() > kabl_cables::MAX_CABLE_PARAMS
            || c.steps.len() > 256
            || c.params
                .iter()
                .any(|(k, v)| k.len() > 128 || !v.is_finite())
            || c.steps.iter().any(|v| !v.is_finite())
        {
            return Err("Invalid cable data".into());
        }
    }
    if p.labels.values().any(|labels| {
        labels.len() > 256 || labels.iter().any(|(k, v)| k.len() > 128 || v.len() > 4096)
    }) {
        return Err("Patch label limit".into());
    }
    // The same cap applies to editor/browser documents and project loads. Reserve space
    // for the version/gain envelope so every accepted patch can also be saved.
    if serde_json::to_vec(p)
        .map_err(|error| error.to_string())?
        .len()
        > MAX_PATCH_BYTES
    {
        return Err("Patch serialized size limit".into());
    }
    Ok(())
}

#[cfg(test)]
mod table_tests {
    use super::*;

    fn state(version: u32) -> SoundState {
        let mut patch = kabl_standalone::default_patch();
        patch.tables.insert(
            1,
            kabl_core::Table {
                name: "t.wav".into(),
                wav: kabl_modules::wavetable::import_wav(&{
                    let mut b = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x44\xac\0\0\x88\x58\x01\0\x02\0\x10\0data".to_vec();
                    b.extend(1200u32.to_le_bytes());
                    for i in 0..600 {
                        b.extend((((i as f32 * 0.07).sin() * 20000.0) as i16).to_le_bytes());
                    }
                    b
                })
                .unwrap(),
            },
        );
        SoundState {
            version,
            patch,
            output_gain: 0.5,
            lanes: crate::automation::per_slot_serde::empty(),
            slot_values: crate::automation::per_slot(|_| 0.),
            expose: Default::default(),
            host_clock: false,
            code: None,
        }
    }

    #[test]
    fn embedded_tables_survive_a_host_project_round_trip() {
        let s = state(5);
        let bytes = serde_json::to_vec(&s).unwrap();
        let back = SoundState::decode(&bytes).unwrap();
        assert_eq!(back.patch.tables, s.patch.tables);
        assert_eq!(back.patch, s.patch);
    }

    #[test]
    fn an_older_or_newer_state_version_is_refused() {
        for v in [1, 2, 3, 4] {
            let err = state(v).validate().unwrap_err();
            assert!(
                err.contains("older kabl development build"),
                "version {v}: {err}"
            );
            let bytes = serde_json::to_vec(&state(v)).unwrap();
            assert!(SoundState::decode(&bytes).is_err(), "decode {v}");
        }
        assert!(state(5).validate().is_ok());
        assert!(state(7).validate().is_err());
    }

    #[test]
    fn a_patch_with_a_shape_is_version_100_with_code_and_without() {
        let mut patch = kabl_standalone::default_patch();
        assert_eq!([false, true].map(|code| version_for(&patch, code)), [5, 6]);
        patch.modules.values_mut().next().unwrap().kind = "shape".into();
        assert_eq!(
            [100; 2],
            [false, true].map(|code| version_for(&patch, code))
        );
    }

    #[test]
    fn no_version_between_6_and_100_is_accepted() {
        for v in 5..=300 {
            let read = state(v).validate();
            assert_eq!(read.is_ok(), matches!(v, 5 | 6 | 100), "{v}: {read:?}");
            if let Err(e) = read {
                assert!(e.contains("made with a newer kabl"), "{e}");
            }
        }
    }

    #[test]
    fn a_patch_over_the_size_limit_is_refused() {
        let mut s = state(5);
        let big = s.patch.tables[&1].clone();
        let mut huge = big.clone();
        huge.wav = {
            let mut w = big.wav.clone();
            w.resize(kabl_core::table::MAX_TABLE_BYTES, 1);
            w
        };
        for slot in 1..=8 {
            s.patch.tables.insert(slot, huge.clone());
        }
        assert!(s.validate().is_err());
    }

    #[test]
    fn a_module_may_store_up_to_1536_params() {
        assert_eq!(kabl_core::MAX_MODULE_PARAMS, 1536);
        let with = |count: usize| {
            let mut s = state(5);
            s.patch.modules.insert(
                900,
                kabl_core::ModuleState {
                    kind: "cues".into(),
                    pos: Default::default(),
                    params: (0..count).map(|i| (format!("cue1.p{i}"), 1.0)).collect(),
                },
            );
            SoundState::decode(&serde_json::to_vec(&s).unwrap())
        };
        with(1536).unwrap();
        assert_eq!(with(1537).unwrap_err(), "Invalid module data");
    }
}

#[cfg(test)]
mod panel_tests {
    use super::*;
    #[test]
    fn artwork_and_panel_edits_recall_without_changing_native_identity() {
        let mut e = kabl_ui::PatchEditor::seed_from(&kabl_standalone::default_patch());
        let id = kabl_ui::composites::encapsulate(
            &mut e,
            std::collections::BTreeSet::from([2, 3, 4, 5]),
            Default::default(),
            "Voice",
        )
        .unwrap();
        kabl_ui::composites::add_exposure(
            &mut e,
            id,
            kabl_core::PortRef::Param {
                id: 3,
                param: "cutoff_hz".into(),
            },
            true,
        )
        .unwrap();
        let mut c = e.state().composites[&id].clone();
        let key = *c.controls.keys().next().unwrap();
        let mut panel = kabl_core::panel::Panel::default();
        panel.light = Some(kabl_core::panel::Artwork {
            name: "voice.png".into(),
            png: include_bytes!("../../../docs/panel-authoring/examples/art/voice-light.png")
                .to_vec(),
        });
        panel.placements.insert(
            key,
            kabl_core::panel::Placement {
                kind: kabl_core::panel::Kind::Knob,
                x: 12.,
                y: 72.,
                width: 84.,
                height: 110.,
                source: None,
                label: None,
                icons: Vec::new(),
            },
        );
        c.panel = Some(Box::new(panel));
        kabl_ui::composites::set(&mut e, id, c).unwrap();
        let mut state = SoundState {
            version: 5,
            patch: e.state().clone(),
            output_gain: 0.4,
            lanes: crate::automation::per_slot_serde::empty(),
            slot_values: crate::automation::per_slot(|_| 0.),
            expose: Default::default(),
            host_clock: false,
            code: None,
        };
        let target = crate::automation::Target {
            module: 3,
            kind: "filter.svf".into(),
            param: "cutoff_hz".into(),
        };
        state.lanes[0].target = Some(target.clone());
        let original = serde_json::to_vec(&state).unwrap();
        let recalled = SoundState::decode(&original).unwrap();
        assert_eq!(state.patch, recalled.patch);
        assert_eq!(state.lanes, recalled.lanes);
        let before = crate::automation::resolve(&state.patch, &target)
            .unwrap()
            .target;
        state
            .patch
            .composites
            .get_mut(&id)
            .unwrap()
            .controls
            .get_mut(&key)
            .unwrap()
            .label = "Warmth".into();
        state
            .patch
            .composites
            .get_mut(&id)
            .unwrap()
            .panel
            .as_mut()
            .unwrap()
            .placements
            .get_mut(&key)
            .unwrap()
            .x = 112.;
        state.validate().unwrap();
        assert_eq!(
            crate::automation::resolve(&state.patch, &target)
                .unwrap()
                .target,
            before
        );
        state
            .patch
            .composites
            .get_mut(&id)
            .unwrap()
            .panel
            .as_mut()
            .unwrap()
            .light
            .as_mut()
            .unwrap()
            .png
            .truncate(33);
        assert!(SoundState::decode(&serde_json::to_vec(&state).unwrap()).is_err());
    }
}

#[cfg(test)]
mod envelope_tests {
    use super::*;
    use crate::automation::{per_slot, Lane, Target, SLOTS};

    fn state(patch: PatchState, lanes: crate::automation::Lanes) -> SoundState {
        SoundState {
            version: 6,
            patch,
            output_gain: 1.0,
            lanes,
            slot_values: per_slot(|_| f32::MIN_POSITIVE),
            expose: Some(Default::default()),
            host_clock: true,
            code: None,
        }
    }

    #[test]
    fn every_slot_bound_to_the_longest_target_names_fits_the_envelope() {
        let lanes = per_slot(|i| Lane {
            target: Some(Target {
                module: u64::MAX - 1 - i as u64,
                kind: "k".repeat(MAX_TARGET_KIND),
                param: "p".repeat(MAX_TARGET_PARAM),
            }),
            retired: false,
        });
        let patch = PatchState::new();
        let patch_bytes = serde_json::to_vec(&patch).unwrap().len();
        let bytes = serde_json::to_vec(&state(patch, lanes)).unwrap().len();
        let envelope = bytes - patch_bytes;
        assert!(
            envelope <= ENVELOPE_BYTES && envelope > ENVELOPE_BYTES / 2,
            "{envelope} bytes"
        );
    }

    #[test]
    fn a_state_with_every_slot_bound_saves_and_loads_back() {
        // The built-in kind whose eight longest params make the longest targets, on as many
        // modules as a patch may hold: eight lanes each fill every slot.
        let per_module = SLOTS / 128;
        let longest = |info: &kabl_modules::ModuleInfo| {
            let mut names: Vec<&str> = info.params.iter().map(|p| p.name).collect();
            names.sort_by_key(|n| std::cmp::Reverse(n.len()));
            names.truncate(per_module);
            names
        };
        let info = kabl_modules::registry::all_infos()
            .iter()
            .filter(|i| i.params.len() >= per_module)
            .filter(|i| !matches!(i.kind, "delay" | "reverb" | "chorus"))
            .max_by_key(|i| {
                longest(i)
                    .iter()
                    .map(|n| i.kind.len() + n.len())
                    .sum::<usize>()
            })
            .unwrap();
        let mut patch = PatchState::new();
        let mut lanes = crate::automation::per_slot_serde::empty();
        for m in 0..128u64 {
            let module = u64::MAX - 1 - m;
            patch.modules.insert(
                module,
                kabl_core::ModuleState {
                    kind: info.kind.into(),
                    pos: Default::default(),
                    params: Default::default(),
                },
            );
            for (j, name) in longest(info).into_iter().enumerate() {
                lanes[m as usize * per_module + j] = Lane {
                    target: Some(Target {
                        module,
                        kind: info.kind.into(),
                        param: name.into(),
                    }),
                    retired: false,
                };
            }
        }
        assert!(lanes.iter().all(|l| l.target.is_some()));
        let saved = state(patch, lanes);
        let bytes = serde_json::to_vec(&saved).unwrap();
        let back = SoundState::decode(&bytes).unwrap();
        assert_eq!(back.lanes, saved.lanes);
        assert_eq!(back.slot_values, saved.slot_values);
    }
}
