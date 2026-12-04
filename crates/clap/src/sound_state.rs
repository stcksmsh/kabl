//! Versioned complete sound state: graph, parameter bases, routing and labels, never keys or
//! device/session machinery. Built-ins have no external audio/code dependencies in D07.
use kabl_core::PatchState;
use serde::{Deserialize, Serialize};

// Keep the D07 patch bound unchanged; reserve bounded space for the new envelope.
/// Embedded custom-module code (binary, before hex): every blob, reference and kept setting.
pub const MAX_CODE_BYTES: usize = 8 * 1024 * 1024;
/// Room for the envelope beside the patch: up to `SLOTS` lanes with their values.
const ENVELOPE_BYTES: usize = 256 * 1024;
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
        let state: Self = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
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
    /// exposing a custom module's port validates against the blob the state embeds.
    pub fn validate_in(&self, scope: &kabl_modules::code::CodeScope) -> Result<(), String> {
        self.validate_envelope()?;
        validate_patch_in(&self.patch, scope)
    }
    /// Everything but the patch's own validation, which needs the code scope: version, gain,
    /// lanes and the code section's size. `load` runs it before registering any code.
    pub fn validate_envelope(&self) -> Result<(), String> {
        if self.version < 5 {
            return Err(
                "Sound state made by an older kabl development build; not supported".into(),
            );
        }
        if self.version > 6 {
            return Err("Unsupported sound state version".into());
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
                    || crate::automation::resolve(&self.patch, target).is_none()
                    || !seen.insert((target.module, &target.param))
                {
                    return Err("Invalid automation mapping".into());
                }
            }
        }
        Ok(())
    }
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
        if m.kind.len() > 64
            || m.params.len() > 256
            || !m.pos.x.is_finite()
            || !m.pos.y.is_finite()
            || m.params
                .iter()
                .any(|(k, v)| k.len() > 128 || !v.is_finite())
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
