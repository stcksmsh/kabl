//! A part that refers to a Sound instead of holding a copy (docs/presets/ORGANISATION.md 5.1).
//!
//! A module of kind `sound` stands for the referenced Sound; its side-table entry
//! ([`PatchState::sounds`], set by `Op::SetSound`) names the Sound, and the values a part changes
//! are params on that module: `k.<inner id>.<param>` for a pinned knob, `m1`..`m8` for a named
//! macro, and `transpose`, `level_db` and `pan`. On a drum kit preset the `level_db`, `pan`,
//! `transpose`, `mute` and `solo` of a slot need no pin. The Sound's own modules never enter the
//! log; the engine expands them in place of the reference before it compiles.
//!
//! [`Linker`] turns a preset id into the Sound's state. It runs on the UI/control thread (it
//! reads files), never on the audio thread.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::{ModuleId, PatchState};

/// The kind of the module that stands for a referenced Sound.
pub const SOUND_KIND: &str = "sound";

/// The kind of the module that stands for a drum kit.
pub const KIT_KIND: &str = "kit";

/// The kind of the module that stands for one slot of a kit. Its side-table entry names its hit.
pub const SLOT_KIND: &str = "kit.slot";

/// The kind of the entry module of a drum hit.
pub const PAD_KIND: &str = "drum.pad";

/// Inner module and cable ids of a Sound must stay below this, so they fit the namespace the
/// engine expands them into and leave room for the modules it inserts.
pub const MAX_INNER_ID: u64 = (1 << 24) - 16;

/// The module ids of a preset's kit and slots must stay below this: the hits come in under ids
/// that hold the part's, the slot's and their own.
pub const MAX_KIT_ID: ModuleId = 1 << 16;

/// The label key that marks a module of a Sound as part of its FX partition (5.1.1).
pub const FX_LABEL: &str = "fx";

/// The param on a `sound` module that selects its FX mode: 1.0 plays the part dry (without the
/// Sound's FX partition), absent or 0.0 plays it full.
pub const DRY: &str = "dry";

/// The modules `state` marks as its FX partition (an [`FX_LABEL`] label).
pub fn fx_modules(state: &PatchState) -> BTreeSet<ModuleId> {
    state
        .labels
        .iter()
        .filter(|(_, labels)| labels.contains_key(FX_LABEL))
        .map(|(&id, _)| id)
        .collect()
}

/// What a `sound` module refers to: the library id (`factory:<rel>` or `user:<name>`), the
/// content hash of the Sound when it was chosen, and its name then (shown when it is missing).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoundRef {
    pub preset: String,
    pub hash: String,
    pub name: String,
}

/// A Sound loaded for expansion.
#[derive(Debug, Clone, PartialEq)]
pub struct Linked {
    pub state: PatchState,
    /// [`content_hash`] of `state`.
    pub hash: String,
    pub name: String,
    /// The performance-panel pins (`pin.<param>` on a module): the knobs a part may set.
    pub pins: BTreeSet<(ModuleId, String)>,
    /// Named macros (`name.mN` labels) by `mN`, with the module that holds each.
    pub macros: BTreeMap<String, ModuleId>,
    /// The modules marked as the FX partition ([`fx_modules`]); the engine checks the rules.
    pub fx: BTreeSet<ModuleId>,
    /// The `kit` of a drum kit preset: a Sound with exactly one.
    pub kit: Option<ModuleId>,
    /// False when the Sound cannot be expanded: it has tables, embedded code, a nested `sound`
    /// module, not exactly one `out`, more than one `midi.in`, or an id past [`MAX_INNER_ID`]; or
    /// it has slots without a kit, two kits, or a kit with a `midi.in` or with an id of its own or
    /// of a slot past [`MAX_KIT_ID`].
    pub supported: bool,
    /// Whether the Sound is a drum hit, which a kit slot can play: supported, with exactly one
    /// `drum.pad`, no `midi.in` and no kit.
    pub hit: bool,
}

/// SHA-256 of the state as `format::save` writes it to `checkpoint.json`, in lower-case hex.
pub fn content_hash(state: &PatchState) -> String {
    // Every key is a string or an integer and serde_json writes non-finite floats as null, so
    // serialising a state cannot fail.
    let text = serde_json::to_string_pretty(state).expect("a patch state serialises");
    crate::embedded::hash_hex(&crate::embedded::hash_of(text.as_bytes()))
}

/// Finds and loads referenced Sounds: `factory:<rel>` under the factory root, `user:<name>`
/// under the user root, each as `<rel>.kabl` or a `<rel>/` patch folder. Loaded Sounds are
/// cached for the life of the linker.
#[derive(Debug, Default)]
pub struct Linker {
    factory: Option<PathBuf>,
    user: Option<PathBuf>,
    cache: Mutex<HashMap<String, Arc<Linked>>>,
}

impl Linker {
    pub fn new(factory: Option<PathBuf>, user: Option<PathBuf>) -> Self {
        Linker {
            factory,
            user,
            cache: Mutex::new(HashMap::new()),
        }
    }

    /// Where `preset` lives, or `None` for an unknown origin, a missing file, or a path that is
    /// empty, absolute or climbs out of its root (`..`).
    pub fn path(&self, preset: &str) -> Option<PathBuf> {
        let (origin, rel) = preset.split_once(':')?;
        let root = match origin {
            "factory" => self.factory.as_ref()?,
            "user" => self.user.as_ref()?,
            _ => return None,
        };
        let rel = Path::new(rel);
        if rel.as_os_str().is_empty()
            || !rel.components().all(|c| matches!(c, Component::Normal(_)))
        {
            return None;
        }
        let base = root.join(rel);
        let mut file = base.clone().into_os_string();
        file.push(".kabl");
        let file = PathBuf::from(file);
        if file.is_file() {
            Some(file)
        } else if base.join("meta.toml").is_file() {
            Some(base)
        } else {
            None
        }
    }

    /// The Sound `preset` names, loaded once and then served from the cache. `None` when it
    /// cannot be found or read.
    pub fn link(&self, preset: &str) -> Option<Arc<Linked>> {
        if let Some(l) = self.cache.lock().ok()?.get(preset) {
            return Some(l.clone());
        }
        let path = self.path(preset)?;
        let fallback = path.file_stem()?.to_string_lossy().into_owned();
        let (state, meta, code) = if path.is_file() {
            let (log, meta, code) = crate::format::load_kabl_full(&path).ok()?;
            (log.state().clone(), meta, !code.is_empty())
        } else {
            let log = crate::format::load(&path).ok()?;
            let meta = std::fs::read_to_string(path.join("sound.toml")).ok();
            (log.state().clone(), meta, false)
        };
        let name = meta
            .and_then(|m| toml::from_str::<toml::Table>(&m).ok())
            .and_then(|t| t.get("name")?.as_str().map(str::to_string))
            .unwrap_or(fallback);
        let linked = Arc::new(Linked::new(state, name, code));
        self.cache
            .lock()
            .ok()?
            .insert(preset.to_string(), linked.clone());
        Some(linked)
    }

    /// Drops every cached Sound, so the next [`Linker::link`] reads each one again.
    pub fn forget(&self) {
        if let Ok(mut cache) = self.cache.lock() {
            cache.clear();
        }
    }
}

impl Linked {
    fn new(state: PatchState, name: String, has_code: bool) -> Self {
        let count = |kind: &str| state.modules.values().filter(|m| m.kind == kind).count();
        let of_kind = |kind: &str| -> Vec<ModuleId> {
            let all = state.modules.iter();
            all.filter(|(_, m)| m.kind == kind)
                .map(|(&id, _)| id)
                .collect()
        };
        let (kits, slots) = (of_kind(KIT_KIND), of_kind(SLOT_KIND));
        let kit = kits.first().copied().filter(|_| kits.len() == 1);
        let kit_fits = match kit {
            Some(k) => {
                count("midi.in") == 0 && k < MAX_KIT_ID && slots.iter().all(|&s| s < MAX_KIT_ID)
            }
            None => kits.is_empty() && slots.is_empty(),
        };
        let supported = !has_code
            && state.tables.is_empty()
            && count(SOUND_KIND) == 0
            && kit_fits
            && count("out") == 1
            && count("midi.in") <= 1
            && state
                .modules
                .keys()
                .chain(state.cables.keys())
                .all(|&id| id < MAX_INNER_ID);
        let hit = supported && kit.is_none() && count(PAD_KIND) == 1 && count("midi.in") == 0;
        let pins = state
            .modules
            .iter()
            .flat_map(|(&id, m)| {
                m.params
                    .keys()
                    .filter_map(move |k| Some((id, k.strip_prefix("pin.")?.to_string())))
            })
            .collect();
        let mut macros = BTreeMap::new();
        for (&id, labels) in &state.labels {
            for key in labels.keys() {
                if let Some(m) = key.strip_prefix("name.") {
                    let n = m.strip_prefix('m').and_then(|n| n.parse::<u8>().ok());
                    if n.is_some_and(|n| (1..=8).contains(&n)) {
                        macros.entry(m.to_string()).or_insert(id);
                    }
                }
            }
        }
        Linked {
            hash: content_hash(&state),
            fx: fx_modules(&state),
            state,
            name,
            pins,
            macros,
            kit,
            supported,
            hit,
        }
    }

    /// Whether the Sound marks any module as FX.
    pub fn marks_fx(&self) -> bool {
        !self.fx.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Op, PatchLog, Source, Vec2};

    fn factory() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../patches")
    }

    #[test]
    fn a_reference_round_trips_through_save_load_and_undo() {
        let r = SoundRef {
            preset: "factory:presets/afterglow".into(),
            hash: "ab".repeat(32),
            name: "Afterglow".into(),
        };
        let mut log = PatchLog::new();
        log.append_new(
            Op::AddModule {
                id: 7,
                kind: SOUND_KIND.into(),
                pos: Vec2::default(),
            },
            0,
            Source::User,
        );
        log.append_new(
            Op::SetSound {
                id: 7,
                value: Some(r.clone()),
            },
            0,
            Source::User,
        );
        assert_eq!(log.state().sounds.get(&7), Some(&r));

        let dir = tempfile::tempdir().unwrap();
        crate::save(dir.path(), &log).unwrap();
        let meta = std::fs::read_to_string(dir.path().join("meta.toml")).unwrap();
        assert!(meta.contains("schema_version = 12"), "{meta}");
        let mut back = crate::load(dir.path()).unwrap();
        assert_eq!(back.state(), log.state());

        back.append_new(Op::RemoveModule { id: 7 }, 0, Source::User);
        assert!(
            back.state().sounds.is_empty(),
            "the reference goes with its module"
        );
        assert!(back.undo());
        assert_eq!(back.state(), log.state());
        assert_eq!(back.state().sounds.get(&7), Some(&r));
    }

    #[test]
    fn the_content_hash_is_the_sha256_of_checkpoint_json() {
        let dir = factory().join("presets/afterglow");
        let bytes = std::fs::read(dir.join("checkpoint.json")).unwrap();
        let want = crate::embedded::hash_hex(&crate::embedded::hash_of(&bytes));
        let linker = Linker::new(Some(factory()), None);
        let l = linker.link("factory:presets/afterglow").unwrap();
        assert_eq!(l.hash, want);
        assert_eq!(l.name, "Afterglow");
        assert!(l.supported);
        assert_eq!(l.macros.len(), 5);
        assert!(!l.pins.is_empty());
    }

    #[test]
    fn linked_lists_the_modules_marked_fx() {
        let mut state = PatchState::new();
        for (id, kind) in [(1, "osc.va"), (2, "delay"), (3, "reverb"), (4, "out")] {
            state.apply(&Op::AddModule {
                id,
                kind: kind.into(),
                pos: Vec2::default(),
            });
        }
        let none = Linked::new(state.clone(), "Plain".into(), false);
        assert!(none.fx.is_empty());
        assert!(!none.marks_fx());

        for id in [2, 3] {
            state.apply(&Op::SetLabel {
                id,
                key: FX_LABEL.into(),
                text: Some("FX".into()),
            });
        }
        state.apply(&Op::SetLabel {
            id: 1,
            key: "name.m1".into(),
            text: Some("Tone".into()),
        });
        let marked = Linked::new(state, "Marked".into(), false);
        assert_eq!(marked.fx, BTreeSet::from([2, 3]));
        assert!(marked.marks_fx());
    }

    #[test]
    fn a_hit_has_one_pad_and_no_midi_in() {
        let link = |kinds: &[&str]| {
            let mut state = PatchState::new();
            for (id, kind) in (1..).zip(kinds) {
                state.apply(&Op::AddModule {
                    id,
                    kind: kind.to_string(),
                    pos: Vec2::default(),
                });
            }
            let l = Linked::new(state, "Hit".into(), false);
            (l.supported, l.hit)
        };
        assert_eq!(link(&[PAD_KIND, "drum.kick", "out"]), (true, true));
        assert_eq!(link(&["drum.kick", "out"]), (true, false));
        assert_eq!(link(&[PAD_KIND, PAD_KIND, "out"]), (true, false));
        assert_eq!(link(&[PAD_KIND, "midi.in", "out"]), (true, false));
        assert_eq!(link(&[PAD_KIND, "drum.kick"]), (false, false));
        assert_eq!(link(&[PAD_KIND, KIT_KIND, "out"]), (true, false));
        assert_eq!(link(&[PAD_KIND, SLOT_KIND, "out"]), (false, false));
    }

    #[test]
    fn a_preset_with_one_kit_is_supported() {
        let link = |modules: &[(ModuleId, &str)]| {
            let mut state = PatchState::new();
            for &(id, kind) in modules {
                state.apply(&Op::AddModule {
                    id,
                    kind: kind.into(),
                    pos: Vec2::default(),
                });
            }
            let l = Linked::new(state, "Kit".into(), false);
            assert!(!l.hit, "{modules:?}");
            l.supported.then_some(l.kit)
        };
        let (kit, slot, out) = (KIT_KIND, SLOT_KIND, "out");
        let last = MAX_KIT_ID - 1;
        assert_eq!(link(&[(1, kit), (2, out)]), Some(Some(1)));
        assert_eq!(
            link(&[(9, kit), (2, out), (3, slot), (last, slot)]),
            Some(Some(9))
        );
        assert_eq!(link(&[(last, kit), (2, out), (3, slot)]), Some(Some(last)));
        // Only the kit and its slots need a low id.
        assert_eq!(link(&[(1, kit), (1 << 16, out)]), Some(Some(1)));
        assert_eq!(
            link(&[(1, kit), (2, out), (3, slot), (4, PAD_KIND)]),
            Some(Some(1))
        );
        assert_eq!(link(&[(2, out)]), Some(None));

        for refused in [
            &[(1, kit), (2, out), (3, slot), (4, kit)][..],
            &[(2, out), (3, slot)],
            &[(1, kit), (2, out), (3, slot), (4, "midi.in")],
            &[(1, kit), (2, out), (3, slot), (4, SOUND_KIND)],
            &[(1, kit), (3, slot)],
            &[(1, kit), (2, out), (1 << 16, slot)],
            &[(1 << 16, kit), (2, out), (3, slot)],
        ] {
            assert_eq!(link(refused), None, "{refused:?}");
        }
    }

    #[test]
    fn a_path_outside_the_root_is_refused() {
        let linker = Linker::new(Some(factory()), Some(factory()));
        for id in [
            "factory:../patches/presets/afterglow",
            "factory:/etc/passwd",
            "user:presets/../presets/afterglow",
            "factory:",
            "other:presets/afterglow",
        ] {
            assert_eq!(linker.path(id), None, "{id}");
        }
        assert!(linker.path("factory:presets/afterglow").is_some());
    }
}
