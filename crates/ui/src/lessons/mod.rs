//! Lessons: optional, revisitable walks through real patches. A lesson is data
//! (`lessons/*.toml` at the repository root, embedded by `build.rs`; format in
//! docs/learning/LESSON-FORMAT.md): a start sound, steps with explicit targets, an anchor to ring
//! and completion conditions from a closed vocabulary that observe the real patch and view.
//!
//! One runner (`run`) for every lesson. It never edits the patch: it opens the start sound
//! through the ordinary unsaved-changes protection and sends audio only from a button the user
//! presses. Nothing is locked. Progress is kept in `library.json` (`library::Prefs::lessons`),
//! shared by the standalone app and the plugin.

mod card;
mod panel;
pub mod patches;
mod run;

use std::collections::BTreeSet;
use std::sync::OnceLock;

use kabl_core::ModuleId;
use serde::{Deserialize, Serialize};

pub use card::card;
pub use panel::{anchor_rect, mark, panel};
pub use run::{first_run, frame, holds, resolve, start, Active, Baseline, Learn};

/// `start.sound` of a lesson over the built-in start patch (`first_run::start_patch`), which is
/// not a library sound.
pub const START_PATCH: &str = "kabl:start";

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lesson {
    /// Stable progress key in `library.json`; never renamed.
    pub id: String,
    pub title: String,
    /// One line under the title on the Learn card.
    pub summary: String,
    /// Shown on the Start card over the rack (lesson 00, the first run) as well as in Learn.
    #[serde(default)]
    pub card: bool,
    pub start: Start,
    #[serde(rename = "step")]
    pub steps: Vec<Step>,
    pub end: End,
}

impl Lesson {
    /// The one line the panel shows when steps for the other app are passed over here.
    pub fn skip_note(&self, plugin: bool) -> Option<String> {
        let k = self.steps.iter().filter(|s| !s.applies(plugin)).count();
        (k > 0).then(|| {
            format!(
                "{k} {} for the {} only, skipped here.",
                if k == 1 { "step is" } else { "steps are" },
                if plugin { "standalone app" } else { "plugin" }
            )
        })
    }
}

/// The patch a lesson opens when started.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Start {
    /// A library id (`factory:…`), or [`START_PATCH`].
    pub sound: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct End {
    /// The last page: a task without guidance.
    pub unguided: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    /// This step is a step of another lesson, as it is there (`all` resolves it). A step with
    /// `include` has no other field.
    #[serde(default)]
    pub include: Option<StepRef>,
    /// A short heading (the Start card shows it above `text`).
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub text: String,
    /// `text` on the Start card in a plugin, where the host's transport decides whether the
    /// sound plays and the host owns the devices. Absent: `text`.
    #[serde(default)]
    pub plugin_text: Option<String>,
    /// "Show" brings this into view (`explain::go`).
    #[serde(default)]
    pub show: Option<Target>,
    /// "Inspect" selects this output in the signal inspector.
    #[serde(default)]
    pub inspect: Option<Port>,
    /// "Play test note" of this many seconds: middle C, the same every time.
    #[serde(default)]
    pub play_note: Option<f32>,
    /// "Open Compare".
    #[serde(default)]
    pub compare: bool,
    /// The Sound-check strip on the Start card: output device, MIDI input and output meter,
    /// remembered for the next launch. Standalone only (a plugin uses the host's devices).
    #[serde(default)]
    pub sound_check: bool,
    /// A `UiState::hits` key to ring while the step shows; a trailing `*` matches any rest.
    #[serde(default)]
    pub anchor: Option<String>,
    /// The step advances by itself once all of these hold. Empty: Next only.
    #[serde(default)]
    pub done: Vec<Cond>,
    /// Where the step applies; elsewhere the runner skips it and the panel says so in a line.
    #[serde(default, rename = "where")]
    pub place: Where,
}

/// Where a step applies: in the standalone app, in the plugin, or both.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Where {
    #[default]
    Both,
    Standalone,
    Plugin,
}

/// What one of the plugin's automation lanes holds this frame: its target and the host's
/// value for it. The plugin editor copies its lanes into `UiState::automation` every frame;
/// the standalone app has none.
#[derive(Debug, Clone, PartialEq)]
pub struct AutomationLane {
    pub module: ModuleId,
    pub kind: String,
    pub param: String,
    /// The host's value, normalized 0..=1.
    pub value: f32,
}

impl Step {
    /// The text to show: `plugin_text` in a plugin (`UiState::devices` is `None` only there),
    /// when the step has one.
    pub fn text_for(&self, plugin: bool) -> &str {
        match &self.plugin_text {
            Some(t) if plugin => t,
            _ => &self.text,
        }
    }

    /// Whether the step applies in a plugin (`plugin`) or in the standalone app.
    pub fn applies(&self, plugin: bool) -> bool {
        match self.place {
            Where::Both => true,
            Where::Standalone => !plugin,
            Where::Plugin => plugin,
        }
    }
}

/// Step `step` (from 1) of the lesson with id `lesson`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StepRef {
    pub lesson: String,
    pub step: usize,
}

/// What a step points at, by explicit identity (id and kind; a route by its endpoints). Never
/// by name: a missing or changed target is reported, not guessed.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Target {
    Control {
        id: ModuleId,
        kind: String,
        param: String,
    },
    /// The modulation route from `from`'s `port` into `to`'s `param`.
    Route {
        from: ModuleId,
        port: String,
        to: ModuleId,
        kind: String,
        param: String,
    },
    Module {
        id: ModuleId,
        kind: String,
    },
}

/// One module output.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Port {
    pub id: ModuleId,
    pub kind: String,
    pub port: String,
}

/// A completion condition. Each observes real state; "since the step started" means against
/// the patch and undo position captured when the step was entered.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Cond {
    /// The open document is this library sound.
    Opened(String),
    /// The parameter moved by at least `by` (in its own units) since the step started.
    ParamMoved {
        id: ModuleId,
        kind: String,
        param: String,
        by: f32,
    },
    /// Any one of these parameters of one module moved by at least `by` since the step started.
    AnyParamMoved {
        id: ModuleId,
        kind: String,
        params: Vec<String>,
        by: f32,
    },
    /// The Sounds view is open.
    SoundsOpen,
    /// A modulation route from `from`'s `port` into `to`'s `param` exists and is not bypassed,
    /// with its depth below `amount_below` when that is given.
    Route {
        from: ModuleId,
        port: String,
        to: ModuleId,
        kind: String,
        param: String,
        #[serde(default)]
        amount_below: Option<f32>,
    },
    /// The signal inspector has this output selected.
    Inspecting { id: ModuleId, port: String },
    /// The Compare reference was restored since the step started (and not undone).
    CompareRestored,
    /// A sound preview in Sounds is playing.
    PreviewPlayed,
    /// A note sounds: computer keys, the key strip, or MIDI.
    NotesPlayed,
    /// The open document is a library sound in the favorites.
    Favorited,
    /// The open document is a user sound with nothing unsaved.
    SavedAsUser,
    /// Explain is open on control `key` of module `id` (from its Perform card's "?").
    ExplainOpen { id: ModuleId, key: String },
    /// Control `param` of module `id` is pinned to Perform.
    Pinned { id: ModuleId, param: String },
    /// Module `id` (of `kind`) has a signal cable path to an output.
    ReachesOutput { id: ModuleId, kind: String },
    /// Both modules are in the patch and no cable runs from `from`'s `port` to `to`'s `input`.
    CableRemoved {
        from: ModuleId,
        port: String,
        to: ModuleId,
        input: String,
    },
    /// The Perform view is open.
    PerformOpen,
    /// A cue of `cues` module `id` was launched (it is that module's current cue).
    CueLaunched { id: ModuleId },
    /// A cue of `cues` module `id` has macro targets and a morph, and its targets or morph
    /// changed (or the cue was added) since the step started.
    CueStored { id: ModuleId },
    /// A MIDI CC mapping was added or changed since the step started.
    CcMapped,
    /// A take is recording and has at least `secs` seconds.
    Recorded { secs: f32 },
    /// The plugin host's transport is playing.
    HostPlaying,
    /// The plugin's clocks follow the host.
    HostClock,
    /// A plugin automation lane targets a module of `kind` in the patch.
    AutomationTarget { kind: String },
    /// A plugin automation lane on a module of `kind` has a host value at least `by`
    /// (normalized) away from the patch's own value: the host's automation moves it.
    AutomationMoved { kind: String, by: f32 },
    /// Module `id` is no longer in the patch.
    ModuleRemoved { id: ModuleId },
    /// A cable runs from `port` of a module of kind `from` to `input` of a module of kind `to`.
    /// By kind, as are the conditions below: the lesson cannot know the ids of modules the
    /// user adds.
    Connected {
        from: String,
        port: String,
        to: String,
        input: String,
    },
    /// A module of kind `from` has a signal cable path to a module of kind `to`.
    Path { from: String, to: String },
    /// A route from `port` of a module of kind `from` into `param` of a module of kind `to`
    /// exists and is not bypassed.
    Modulates {
        from: String,
        port: String,
        to: String,
        param: String,
    },
    /// `param` of a module of `kind` moved by at least `by` since the step started (from its
    /// default on a module added since).
    KindMoved {
        kind: String,
        param: String,
        by: f32,
    },
    /// A clock in the patch is running.
    ClockRunning,
    /// A composite of the user's own (not a factory definition) holds modules `ids`.
    Encapsulated { ids: Vec<ModuleId> },
    /// A composite of the user's own exposes at least `controls` controls besides the ones
    /// encapsulating made from pinned knobs, and at least `ports` ports.
    Exposed { controls: usize, ports: usize },
    /// A composite of the user's own in the patch has a version published to the user library.
    Published,
    /// The insides of a composite of definition `definition` are open in the rack.
    CompositeOpen { definition: String },
}

/// Progress of one lesson, by `Lesson::id`, in `library.json`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    /// The step the user was last on (the step count on the unguided page); reopening the
    /// lesson resumes there.
    pub step: usize,
    /// Reached the end at least once.
    pub done: bool,
}

/// Parses one lesson file. `name` is only for the message.
pub fn parse(name: &str, text: &str) -> Result<Lesson, String> {
    let l: Lesson = toml::from_str(text).map_err(|e| format!("lessons/{name}: {e}"))?;
    let bad = |what: &str| Err(format!("lessons/{name}: {what}"));
    if l.id.trim().is_empty() || l.title.trim().is_empty() {
        return bad("`id` and `title` must not be empty");
    }
    if l.steps.is_empty() {
        return bad("needs at least one [[step]]");
    }
    for (i, s) in l.steps.iter().enumerate() {
        let n = i + 1;
        if let Some(r) = &s.include {
            let only = Step {
                include: Some(r.clone()),
                ..Step::default()
            };
            if *s != only {
                return bad(&format!(
                    "step {n}: a step with `include` has no other field"
                ));
            }
            continue;
        }
        if s.text.trim().is_empty() {
            return bad(&format!("step {n}: `text` is empty"));
        }
        if s.plugin_text
            .as_deref()
            .is_some_and(|t| t.trim().is_empty())
        {
            return bad(&format!("step {n}: `plugin_text` is empty"));
        }
        if s.play_note
            .is_some_and(|t| !(t.is_finite() && t > 0.0 && t <= 30.0))
        {
            return bad(&format!("step {n}: `play_note` must be 0 < seconds <= 30"));
        }
        if s.anchor.as_deref().is_some_and(|a| a.trim().is_empty()) {
            return bad(&format!("step {n}: `anchor` is empty"));
        }
        for c in &s.done {
            match c {
                Cond::ParamMoved { by, .. } if !(by.is_finite() && *by > 0.0) => {
                    return bad(&format!("step {n}: `param_moved.by` must be above 0"));
                }
                Cond::AnyParamMoved { by, params, .. }
                    if !(by.is_finite() && *by > 0.0) || params.is_empty() =>
                {
                    return bad(&format!(
                        "step {n}: `any_param_moved` needs `params` and a `by` above 0"
                    ));
                }
                Cond::Route {
                    amount_below: Some(a),
                    ..
                } if !a.is_finite() => {
                    return bad(&format!("step {n}: `route.amount_below` must be a number"));
                }
                Cond::Recorded { secs } if !(secs.is_finite() && *secs > 0.0) => {
                    return bad(&format!("step {n}: `recorded.secs` must be above 0"));
                }
                Cond::AutomationMoved { by, .. }
                    if !(by.is_finite() && *by > 0.0 && *by <= 1.0) =>
                {
                    return bad(&format!(
                        "step {n}: `automation_moved.by` must be 0 < by <= 1"
                    ));
                }
                Cond::KindMoved { by, .. } if !(by.is_finite() && *by > 0.0) => {
                    return bad(&format!("step {n}: `kind_moved.by` must be above 0"));
                }
                Cond::Encapsulated { ids } if ids.is_empty() => {
                    return bad(&format!("step {n}: `encapsulated.ids` is empty"));
                }
                _ => {}
            }
        }
    }
    Ok(l)
}

/// The embedded lesson files: (file name, text), in file-name order.
const FILES: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/lessons.rs"));

/// Replaces every `include` step with the step it names, which must be in one of `lessons` and
/// not an `include` itself. A lesson with a bad `include` is left out, with the reason.
fn resolve_includes(lessons: Vec<Lesson>) -> (Vec<Lesson>, Vec<String>) {
    let find = |r: &StepRef| -> Result<Step, String> {
        let l = lessons
            .iter()
            .find(|l| l.id == r.lesson)
            .ok_or(format!("includes unknown lesson {:?}", r.lesson))?;
        match r.step.checked_sub(1).and_then(|k| l.steps.get(k)) {
            Some(s) if s.include.is_none() => Ok(s.clone()),
            Some(_) => Err(format!("{:?} step {} is an include", r.lesson, r.step)),
            None => Err(format!("{:?} has no step {}", r.lesson, r.step)),
        }
    };
    let mut errors = Vec::new();
    let resolved = lessons
        .iter()
        .filter_map(|l| {
            let steps: Result<Vec<Step>, String> = l
                .steps
                .iter()
                .map(|s| s.include.as_ref().map_or_else(|| Ok(s.clone()), find))
                .collect();
            match steps {
                Ok(steps) => Some(Lesson { steps, ..l.clone() }),
                Err(e) => {
                    errors.push(format!("lesson {:?}: {e}", l.id));
                    None
                }
            }
        })
        .collect();
    (resolved, errors)
}

/// Every lesson that parses, in file-name order, `include` steps resolved. A bad file (caught
/// by the tests before it can ship) is left out with an error in the log; so is a second
/// lesson with an id already used.
pub fn all() -> &'static [Lesson] {
    static ALL: OnceLock<Vec<Lesson>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut ids = BTreeSet::new();
        let parsed = FILES
            .iter()
            .filter_map(|(name, text)| match parse(name, text) {
                Ok(l) if ids.insert(l.id.clone()) => Some(l),
                Ok(l) => {
                    log::error!(target: "lesson", "lessons/{name}: id {:?} used twice", l.id);
                    None
                }
                Err(e) => {
                    log::error!(target: "lesson", "{e}");
                    None
                }
            })
            .collect();
        let (lessons, errors) = resolve_includes(parsed);
        for e in errors {
            log::error!(target: "lesson", "{e}");
        }
        lessons
    })
}

#[cfg(test)]
mod tests;
