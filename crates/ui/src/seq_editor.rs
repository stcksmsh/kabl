//! The drawer's sequencer and cues editors.

use super::*;

/// A seq param's value in the patch (its default when unset).
fn seq_value(state: &PatchState, id: ModuleId, name: &str) -> f32 {
    let info = registry::info_for("seq").and_then(|i| i.params.iter().find(|p| p.name == name));
    state
        .modules
        .get(&id)
        .and_then(|m| m.params.get(name).copied())
        .or(info.map(|p| p.default))
        .unwrap_or(0.0)
}

/// Writes seq params as part of one drag: the first write of a press opens the undo step.
fn seq_write(editor: &mut PatchEditor, ui: &egui::Ui, id: ModuleId, name: &str, v: f32) {
    let key = Id::new(("seq-gesture", id));
    let open = ui.data(|d| d.get_temp::<bool>(key)).unwrap_or(false);
    let target = kabl_core::ParamTarget::Module {
        id,
        param: name.into(),
    };
    editor.set_param_gesture(target, v, !open);
    ui.data_mut(|d| d.insert_temp(key, true));
}

/// A label, a slider and the slider's mono readout, writing `name`.
#[allow(clippy::too_many_arguments)]
fn seq_slider(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    st: &Style,
    id: ModuleId,
    label: &str,
    name: &str,
    range: std::ops::RangeInclusive<f64>,
    whole: bool,
    readout: String,
) {
    let mut v = f64::from(seq_value(editor.state(), id, name));
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(96.0, st.metrics.slider_h), Sense::hover());
        ui.painter().text(
            r.left_center(),
            egui::Align2::LEFT_CENTER,
            label,
            st.font(style::Role::Body),
            st.roles.text,
        );
        // No slider snap: it would write a fractional value (a face drag leaves one) back rounded.
        let resp = kit::slider(ui, st, &mut v, range, None, &readout);
        ui_state.record(format!("seq-{name}:{id}"), resp.rect);
        if resp.changed() {
            let v = if whole { v.round() } else { v };
            seq_write(editor, ui, id, name, v as f32);
        }
    });
    ui.add_space(10.0);
}

/// A stepped seq param as a labelled segmented row (direction, gate mode).
fn seq_choice(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    st: &Style,
    id: ModuleId,
    label: &str,
    name: &str,
) {
    let Some(labels) = routing::step_labels("seq", name) else {
        return;
    };
    let cur = seq_value(editor.state(), id, name).round() as usize;
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(96.0, st.metrics.control_h), Sense::hover());
        ui.painter().text(
            r.left_center(),
            egui::Align2::LEFT_CENTER,
            label,
            st.font(style::Role::Body),
            st.roles.text,
        );
        kit::segmented(ui, st, |ui| {
            for (k, l) in labels.iter().enumerate() {
                let r = kit::seg(ui, st, &kabl_title(l), k == cur);
                ui_state.record(format!("seq-{name}:{id}.{k}"), r.rect);
                if r.clicked() && k != cur {
                    editor.set_param(id, name, k as f32);
                }
            }
        });
    });
}

/// "FWD" -> "Fwd": the face's caps labels in the drawer's sentence case.
fn kabl_title(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_string() + &c.as_str().to_lowercase())
        .unwrap_or_default()
}

/// The drawer's sequencer editor (G4 `seq-pattern-editor`): header, the bank being edited and
/// its menu, what plays and the launch quantise, the step grid of the edited bank (pitch, gate,
/// velocity, probability, ratchet) with the playhead, then length, gate length, transpose,
/// direction and gate mode.
pub(crate) fn seq_panel(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    id: ModuleId,
    edit: usize,
) {
    let st = ui_state.style.clone();
    let st = &*st;
    if !ui.input(|i| i.pointer.any_down()) {
        ui.data_mut(|d| d.insert_temp(Id::new(("seq-gesture", id)), false));
    }
    // Header: title, kind chip, Explain.
    ui.horizontal(|ui| {
        kit::label(ui, st, style::Role::H3, kit::Tone::Text, "Sequencer");
        kit::tag(
            ui,
            st,
            &crate::names::rack_title(editor.state(), id),
            st.roles.text2,
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let r = ui.add(
                kit::Button::new(st, "Explain")
                    .ghost()
                    .small()
                    .tone(kit::Tone::Accent),
            );
            ui_state.record(format!("explain-module:{id}"), r.rect);
            if r.clicked() {
                explain::open(ui_state, explain::Subject::Module(id), None);
            }
            let r = kit::icon_menu(ui, st, kit::Ic::More, |ui| {
                bank_menu(editor, ui_state, ui, id, edit)
            });
            ui_state.record(format!("seq-bank-menu:{id}"), r.rect);
        });
    });
    ui.add_space(st.sp(2));
    // Edit A-D, Page 1-4 (which eight steps the grid shows) and the bank's menu.
    let page = ui_state.edit_page.get(&id).copied().unwrap_or(0);
    ui.horizontal(|ui| {
        kit::section(ui, st, "Edit");
        kit::segmented(ui, st, |ui| {
            for b in 0..seq::BANKS {
                let r = kit::seg(ui, st, seq::BANK_NAMES[b], b == edit);
                ui_state.record(format!("drawer-bank:{id}.{b}"), r.rect);
                if r.clicked() {
                    ui_state.edit_bank.insert(id, b);
                }
            }
        });
    });
    ui.horizontal(|ui| {
        kit::section(ui, st, "Page");
        kit::segmented(ui, st, |ui| {
            for pg in 0..seq::STEPS / seq::PAGE_STEPS {
                let r = kit::seg(ui, st, &(pg + 1).to_string(), pg == page);
                ui_state.record(format!("drawer-page:{id}.{pg}"), r.rect);
                if r.clicked() {
                    ui_state.pick_page(id, pg);
                }
            }
        });
    });
    // What plays, and the launch settings behind the quantise label.
    let state = editor.state();
    let (playing, queued) = ui_state
        .seq_banks
        .get(&id)
        .copied()
        .unwrap_or((banks::startup(state, id), None));
    let mut line = format!("Playing {}", banks::title(state, id, playing));
    if let Some(q) = queued {
        line += &format!(" · queued {}", banks::title(state, id, q));
    }
    let timing = banks::timing(state, id);
    let timing_name = banks::TIMINGS
        .iter()
        .find(|t| t.0 == timing)
        .map_or("", |t| t.1);
    // The launch button reads "Next bar" (the menu keeps "Bar").
    let timing_label = if timing == kabl_engine::patch_engine::Timing::Now {
        timing_name.to_string()
    } else {
        format!("Next {}", timing_name.to_lowercase())
    };
    let (mut pick, mut tpick) = (None, None);
    ui.horizontal(|ui| {
        kit::label(ui, st, style::Role::Value, kit::Tone::Text2, &line);
        if queued.is_some() {
            let r = ui
                .add(kit::Button::new(st, "Cancel").ghost().small())
                .on_hover_text("Drop the queued launch");
            ui_state.record(format!("bank-cancel:{id}"), r.rect);
            if r.clicked() {
                ui_state.launches.push(Command::Cancel(Some(id)));
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let r = ui.add(kit::Button::new(st, &timing_label).ghost().small());
            ui_state.record(format!("seq-launch:{id}"), r.rect);
            let dot = pos2(r.rect.left() - 4.0, r.rect.center().y);
            ui.painter().circle_filled(dot, 3.5, st.roles.accent);
            egui::Popup::menu(&r)
                .frame(kit::popover_frame(st))
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .width(220.0)
                .show(|ui| {
                    kit::section(ui, st, "Launch");
                    for (i, (t, name)) in banks::TIMINGS.iter().enumerate() {
                        let r = kit::menu_item(ui, st, name, *t == timing);
                        ui_state.record(format!("menu:seq-timing.{i}"), r.rect);
                        if r.clicked() {
                            tpick = Some(i);
                            ui.close();
                        }
                    }
                    kit::menu_rule(ui, st);
                    kit::section(ui, st, "Launch on");
                    let chosen = state
                        .modules
                        .get(&id)
                        .and_then(|m| m.params.get(banks::LAUNCH_CLOCK))
                        .map(|&v| v as ModuleId);
                    let r = kit::menu_item(ui, st, "The patched clock", chosen.is_none());
                    ui_state.record("menu:seq-clock.patched".into(), r.rect);
                    if r.clicked() {
                        pick = Some(None);
                        ui.close();
                    }
                    for (&c, _) in state.modules.iter().filter(|(_, m)| m.kind == "clock") {
                        let r = kit::menu_item(
                            ui,
                            st,
                            &crate::names::rack_title(state, c),
                            chosen == Some(c),
                        );
                        ui_state.record(format!("menu:seq-clock.{c}"), r.rect);
                        if r.clicked() {
                            pick = Some(Some(c as f32));
                            ui.close();
                        }
                    }
                });
        });
    });
    if let Some(v) = pick {
        editor.set_presentation(&[(id, banks::LAUNCH_CLOCK.into(), v)]);
    }
    if let Some(i) = tpick {
        let v = (i != 2).then_some(i as f32);
        editor.set_presentation(&[(id, banks::LAUNCH_TIMING.into(), v)]);
    }
    ui.add_space(st.sp(1));

    // The step grid of the edited bank. Values are normalised for the grid and written back
    // in the params' own units.
    let pre = ["", "b.", "c.", "d."][edit];
    let name = |k: &str, i: usize| format!("{pre}{k}{}", i + 1);
    let state = editor.state();
    let lane = |k: &str, scale: f32| -> Vec<f32> {
        (0..seq::PAGE_STEPS)
            .map(|i| seq_value(state, id, &name(k, page * seq::PAGE_STEPS + i)) / scale)
            .collect()
    };
    let (mut pitch, mut gate, mut vel, mut prob, mut ratch) = (
        // ±12 st spans the lane, as in the mockup; larger steps show a full bar.
        lane("p", 12.0),
        lane("g", 1.0),
        lane("v", 100.0),
        lane("r", 100.0),
        lane("k", 1.0),
    );
    let before = [
        pitch.clone(),
        gate.clone(),
        vel.clone(),
        prob.clone(),
        ratch.clone(),
    ];
    let r = &st.roles;
    let mut lanes = [
        kit::g4::Lane {
            unit: "st",
            color: Some(r.pitch),
            height: Some(86.0),
            readout: Some(|v| format!("{:+}", (v * 12.0).round() as i32).replace("+0", "0")),
            ..kit::g4::Lane::new(
                "Pitch",
                kit::g4::LaneKind::Bars { bipolar: true },
                &mut pitch,
            )
        },
        kit::g4::Lane {
            color: Some(r.gate),
            ..kit::g4::Lane::new("Gate", kit::g4::LaneKind::Gate, &mut gate)
        },
        kit::g4::Lane {
            color: Some(r.gate),
            ..kit::g4::Lane::new("Vel", kit::g4::LaneKind::Bars { bipolar: false }, &mut vel)
        },
        kit::g4::Lane::new(
            "Prob",
            kit::g4::LaneKind::Bars { bipolar: false },
            &mut prob,
        ),
        kit::g4::Lane::new("Ratchet", kit::g4::LaneKind::Count { max: 4 }, &mut ratch),
    ];
    let playhead = ui_state
        .seq_steps
        .get(&id)
        .and_then(|s| s.checked_sub(page * seq::PAGE_STEPS))
        .filter(|&s| s < seq::PAGE_STEPS);
    let w = ui.available_width();
    let resp = kit::g4::step_grid(ui, st, &mut lanes, playhead, w, true);
    ui_state.record(format!("seq-grid:{id}"), resp.rect);
    if resp.changed() {
        let after = [pitch, gate, vel, prob, ratch];
        for ((k, scale), (a, b)) in [
            ("p", 12.0),
            ("g", 1.0),
            ("v", 100.0),
            ("r", 100.0),
            ("k", 1.0),
        ]
        .into_iter()
        .zip(before.iter().zip(after.iter()))
        {
            for i in 0..seq::PAGE_STEPS {
                if a[i] != b[i] {
                    let v = b[i] * scale;
                    let v = if k == "p" { v.round() } else { v };
                    seq_write(editor, ui, id, &name(k, page * seq::PAGE_STEPS + i), v);
                }
            }
        }
    }
    ui.add_space(st.sp(2));
    kit::rule(ui, st);
    ui.add_space(st.sp(2));
    let len = seq_value(editor.state(), id, &format!("{pre}length"));
    seq_slider(
        editor,
        ui_state,
        ui,
        st,
        id,
        "Length",
        &format!("{pre}length"),
        1.0..=seq::STEPS as f64,
        true,
        format!("{len:.0}"),
    );
    let gl = seq_value(editor.state(), id, &format!("{pre}gate_len"));
    seq_slider(
        editor,
        ui_state,
        ui,
        st,
        id,
        "Gate length",
        &format!("{pre}gate_len"),
        1.0..=100.0,
        false,
        format!("{gl:.0} %"),
    );
    let tr = seq_value(editor.state(), id, "transpose");
    seq_slider(
        editor,
        ui_state,
        ui,
        st,
        id,
        "Transpose",
        "transpose",
        -24.0..=24.0,
        true,
        format!("{tr:+.0} st"),
    );
    // Settings the G4 editor does not show, behind a disclosure.
    let more_id = Id::new(("seq-more", id));
    let mut more = ui.data(|d| d.get_temp::<bool>(more_id)).unwrap_or(false);
    let r = ui.add(kit::Button::new(st, "More").ghost().small().icon(if more {
        kit::Ic::Down
    } else {
        kit::Ic::Right
    }));
    ui_state.record(format!("seq-more:{id}"), r.rect);
    if r.clicked() {
        more = !more;
        ui.data_mut(|d| d.insert_temp(more_id, more));
    }
    if more {
        seq_choice(editor, ui_state, ui, st, id, "Direction", "direction");
        seq_choice(
            editor,
            ui_state,
            ui,
            st,
            id,
            "Gate mode",
            &format!("{pre}gate_mode"),
        );
    }
    ui.add_space(st.sp(3));
    kit::rule(ui, st);
    ui.add_space(st.sp(2));
}

/// A cue's Playing (accent fill) or Queued (accent outline) chip.
fn state_chip(ui: &mut egui::Ui, st: &Style, text: &str, solid: bool) {
    let r = &st.roles;
    let font = st.font(style::Role::Label);
    let g = ui.painter().layout_no_wrap(
        text.to_string(),
        font,
        if solid { r.on_accent } else { r.accent_text },
    );
    let (rect, _) = ui.allocate_exact_size(vec2(g.size().x + 20.0, 22.0), Sense::hover());
    if solid {
        ui.painter().rect_filled(rect, 11.0, r.accent);
    } else {
        ui.painter().rect_stroke(
            rect,
            11.0,
            Stroke::new(1.5, r.accent),
            egui::StrokeKind::Inside,
        );
    }
    let c = g.size();
    ui.painter().galley(rect.center() - c / 2.0, g, r.text);
}

/// A label in the drawer's 96 px label column, then `add` beside it.
fn cue_row(ui: &mut egui::Ui, st: &Style, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(84.0, st.metrics.control_h), Sense::hover());
        ui.painter().text(
            r.left_center(),
            egui::Align2::LEFT_CENTER,
            label,
            st.font(style::Role::Body),
            st.roles.text2,
        );
        add(ui);
    });
}

/// The drawer's cue editor (G4 `cues-editor`): header, the launch quantise for every cue,
/// one card per cue (number, name, what it sets, Playing / Queued; a tap opens its settings:
/// name, capture, delete, clock, launch, a bank or Keep per sequencer, macros and morph),
/// "Add cue from what plays" and a one-line explainer.
pub(crate) fn cues_panel(
    editor: &mut PatchEditor,
    ui_state: &mut UiState,
    ui: &mut egui::Ui,
    id: ModuleId,
) {
    // The drawer's floating scroll bar draws over the right edge of its content: the cards and
    // rows stop short of that edge, which stays where it was.
    let s = ui.spacing().scroll;
    let right = ui.max_rect().right();
    ui.scope(|ui| {
        ui.set_max_width(
            ui.available_width() - (s.bar_inner_margin + s.bar_width + s.bar_outer_margin),
        );
        cues_body(editor, ui_state, ui, id);
    });
    ui.expand_to_include_x(right);
}

fn cues_body(editor: &mut PatchEditor, ui_state: &mut UiState, ui: &mut egui::Ui, id: ModuleId) {
    let st = ui_state.style.clone();
    let st = &*st;
    let state = editor.state();
    let all = cues::cues(state, id);
    let clocks: Vec<ModuleId> = state
        .modules
        .iter()
        .filter(|(_, m)| m.kind == "clock")
        .map(|(&c, _)| c)
        .collect();
    let seqs: Vec<ModuleId> = state
        .modules
        .iter()
        .filter(|(_, m)| matches!(m.kind.as_str(), "seq" | "drum.grid"))
        .map(|(&c, _)| c)
        .collect();
    let is_grid = |s: ModuleId| state.modules.get(&s).is_some_and(|m| m.kind == "drum.grid");
    let playing_now: HashMap<ModuleId, usize> = seqs
        .iter()
        .map(|&s| {
            (
                s,
                ui_state.seq_banks.get(&s).map_or_else(
                    || {
                        if is_grid(s) {
                            state.modules[&s]
                                .params
                                .get("pattern")
                                .map_or(0, |&v| v.round() as usize)
                        } else {
                            banks::startup(state, s)
                        }
                    },
                    |b| b.0,
                ),
            )
        })
        .collect();
    enum Edit {
        /// "Add cue from what plays" in group g.
        Add(usize),
        /// A part group's first cue, holding the chosen sequencers.
        Include(usize, Vec<ModuleId>),
        AddGroup,
        RenameGroup(usize, String),
        DeleteGroup(usize),
        Group(usize, usize),
        Pick(usize, usize, Option<usize>),
        Delete(usize),
        Capture(usize),
        Clock(usize, ModuleId),
        Timing(usize, kabl_engine::patch_engine::Timing),
        TimingAll(kabl_engine::patch_engine::Timing),
        Target(usize, ModuleId, Option<usize>),
        Rename(usize, String),
        Macro(usize, ModuleId, u8, Option<f32>),
        Morph(usize, f32),
        StoreMacros(usize),
        Move(usize, usize),
    }
    let macro_mods: Vec<ModuleId> = state
        .modules
        .iter()
        .filter(|(_, m)| m.kind == "macro")
        .map(|(&c, _)| c)
        .collect();
    let mut edit = None;
    // The name Perform shows for a sequencer's banks ("Bass"), else its rack name.
    let seq_name = |s: ModuleId| {
        state
            .label(s, &format!("{}{}", perform::PIN_PREFIX, perform::BANKS))
            .map_or_else(|| crate::names::rack_title(state, s), str::to_string)
    };
    let groups = cues::groups(state, id);
    let grouped = !groups.is_empty();
    let lanes: Vec<usize> = std::iter::once(0)
        .chain(groups.iter().map(|g| g.g))
        .collect();
    let lane_name = |g: usize| {
        groups
            .iter()
            .find(|x| x.g == g)
            .map_or_else(|| "Sections".to_string(), |x| x.name.clone())
    };
    let group_of: Vec<usize> = all.iter().map(|c| cues::group_of(state, id, c.n)).collect();
    // Each cue's place in its lane from 1: the number a group's cue goes by, as on Perform.
    let place: Vec<usize> = (0..all.len())
        .map(|i| group_of[..=i].iter().filter(|&&g| g == group_of[i]).count())
        .collect();
    // A part group's first cue waiting on which sequencers to include: (group, chosen).
    let include_id = Id::new(("cue-include", id));
    let mut include: Option<(usize, Vec<ModuleId>)> = ui.data(|d| d.get_temp(include_id)).flatten();

    // Header: title, kind chip, Explain.
    ui.horizontal(|ui| {
        kit::label(ui, st, style::Role::H3, kit::Tone::Text, "Cues");
        kit::tag(
            ui,
            st,
            &crate::names::rack_title(editor.state(), id),
            st.roles.text2,
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let r = ui.add(
                kit::Button::new(st, "Explain")
                    .ghost()
                    .small()
                    .tone(kit::Tone::Accent),
            );
            ui_state.record(format!("explain-module:{id}"), r.rect);
            if r.clicked() {
                explain::open(ui_state, explain::Subject::Module(id), None);
            }
        });
    });
    ui.add_space(st.sp(2));
    // Launch: the quantise every cue uses (none lit while the cues differ).
    let common = all
        .first()
        .map(|c| c.timing)
        .filter(|t| all.iter().all(|c| c.timing == *t));
    ui.horizontal(|ui| {
        kit::section(ui, st, "Launch");
        kit::segmented(ui, st, |ui| {
            for (i, (t, name)) in banks::TIMINGS.iter().enumerate() {
                let r = kit::seg(ui, st, name, common == Some(*t));
                ui_state.record(format!("cue-launch:{id}.{i}"), r.rect);
                if r.clicked() {
                    edit = Some(Edit::TimingAll(*t));
                }
            }
        });
    });
    ui.add_space(st.sp(2));
    // Groups: lanes of cues that replace each other, which a section can pick.
    ui.horizontal(|ui| {
        kit::section(ui, st, "Groups");
        let full = groups.len() >= cues::GROUPS;
        let r = ui
            .add(
                kit::Button::new(st, "Add group")
                    .ghost()
                    .small()
                    .icon(kit::Ic::Plus)
                    .enabled(!full),
            )
            .on_hover_text(if full {
                format!("A cues module holds at most {} groups", cues::GROUPS)
            } else {
                "Add a lane of cues that replace each other; a section can pick one".into()
            });
        ui_state.record(format!("cue-group-add:{id}"), r.rect);
        if r.clicked() && !full {
            edit = Some(Edit::AddGroup);
        }
    });
    for gr in &groups {
        ui.horizontal(|ui| {
            group_dot(ui, theme::group_colour(st, gr.g), st.metrics.control_h);
            let buf = Id::new(("cue-group-rename", id, gr.g));
            let mut typing = ui.data(|d| d.get_temp::<String>(buf));
            let w = (ui.available_width() - 90.0).max(100.0);
            let (r, renamed) = name_field(ui, st, &mut typing, &gr.name, "Group name", w);
            ui_state.record(format!("cue-group-name:{id}.{}", gr.g), r.rect);
            if let Some(name) = renamed {
                edit = Some(Edit::RenameGroup(gr.g, name));
            }
            ui.data_mut(|d| match typing {
                Some(t) => {
                    d.insert_temp(buf, t);
                }
                None => {
                    d.remove::<String>(buf);
                }
            });
            let r =
                delete_button(ui, st).on_hover_text("Delete the group; its cues become sections");
            ui_state.record(format!("cue-group-delete:{id}.{}", gr.g), r.rect);
            if r.clicked() {
                edit = Some(Edit::DeleteGroup(gr.g));
            }
        });
    }
    for (t, gs) in cues::conflicts(state, id) {
        let what = match t {
            cues::Target::Seq(s) => seq_name(s),
            cues::Target::Macro(m, k) => state.label(m, &format!("name.m{}", k + 1)).map_or_else(
                || format!("{} m{}", crate::names::rack_title(state, m), k + 1),
                str::to_string,
            ),
        };
        let who: Vec<String> = gs.iter().map(|&g| lane_name(g)).collect();
        kit::paragraph(
            ui,
            st,
            style::Role::Label,
            kit::Tone::Warn,
            format!("Conflict: {what} is set by {}", who.join(" and ")),
        );
    }
    ui.add_space(st.sp(2));

    let bank_of = |s: ModuleId| {
        ui_state
            .seq_banks
            .get(&s)
            .copied()
            .unwrap_or((banks::startup(state, s), None))
    };
    let standing = cues::standing_all(state, id, &all, &bank_of, ui_state);
    let open_id = Id::new(("cue-open", id));
    let mut open: Option<usize> = ui.data(|d| d.get_temp(open_id)).flatten();
    let r = &st.roles;
    // The cue being dragged by its grip, and every card's rect for the drop.
    let drag_id = Id::new(("cue-drag", id));
    let dragging: Option<usize> = ui.data(|d| d.get_temp(drag_id));
    let mut cards: Vec<(usize, Rect)> = Vec::new();
    for &lane in &lanes {
        if grouped {
            ui.add_space(st.sp(1));
            ui.horizontal(|ui| {
                group_dot(ui, theme::group_colour(st, lane), 10.0);
                kit::section(ui, st, lane_name(lane));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let r = ui
                        .add(
                            kit::Button::new(st, "Add cue")
                                .ghost()
                                .small()
                                .icon(kit::Ic::Plus)
                                .enabled(all.len() < kabl_modules::builtins::CUES),
                        )
                        .on_hover_text(if lane == 0 {
                            "Add a section from what plays"
                        } else {
                            "Add a cue holding what this group's sequencers and macros play now"
                        });
                    ui_state.record(format!("cue-add:{id}.{lane}"), r.rect);
                    if r.clicked() {
                        edit = Some(Edit::Add(lane));
                    }
                });
            });
            ui.add_space(st.sp(1));
            if let Some((_, chosen)) = include.as_mut().filter(|i| i.0 == lane) {
                let mut cancel = false;
                egui::Frame::new()
                    .stroke(Stroke::new(1.0, r.line))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        kit::paragraph(
                            ui,
                            st,
                            style::Role::Body,
                            kit::Tone::Text,
                            format!("First {} cue: which sequencers does it play?", lane_name(lane)),
                        );
                        kit::paragraph(
                            ui,
                            st,
                            style::Role::Label,
                            kit::Tone::Text2,
                            "It holds the bank each plays now; the group's next cues capture the same ones.",
                        );
                        for &s in &seqs {
                            let mut on = chosen.contains(&s);
                            let r = kit::g4::checkbox(ui, st, &mut on, &seq_name(s));
                            ui_state.record(format!("cue-include:{id}.{s}"), r.rect);
                            if r.clicked() {
                                if chosen.contains(&s) {
                                    chosen.retain(|&x| x != s);
                                } else {
                                    chosen.push(s);
                                }
                            }
                        }
                        ui.horizontal(|ui| {
                            let r = ui
                                .add(kit::Button::new(st, "Add cue").small().enabled(!chosen.is_empty()))
                                .on_hover_text(if chosen.is_empty() {
                                    "Tick at least one sequencer"
                                } else {
                                    "Add the cue"
                                });
                            ui_state.record(format!("cue-include-add:{id}"), r.rect);
                            if r.clicked() && !chosen.is_empty() {
                                edit = Some(Edit::Include(lane, chosen.clone()));
                            }
                            let r = ui.add(kit::Button::new(st, "Cancel").ghost().small());
                            ui_state.record(format!("cue-include-cancel:{id}"), r.rect);
                            cancel = r.clicked();
                        });
                    });
                ui.add_space(st.sp(2));
                if cancel {
                    include = None;
                }
            }
        }
        for i in (0..all.len()).filter(|&i| group_of[i] == lane) {
            let (c, &(playing, queued)) = (&all[i], &standing[i]);
            let lit = playing || queued;
            let frame = egui::Frame::new()
                .fill(if playing {
                    if st.dark {
                        r.raised
                    } else {
                        r.surface
                    }
                } else {
                    Color32::TRANSPARENT
                })
                .stroke(Stroke::new(
                    if lit { 1.5 } else { 1.0 },
                    if lit { r.accent } else { r.line },
                ))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::symmetric(12, 10));
            let card = frame.show(ui, |ui| {
                ui.set_width(ui.available_width());
                let head = ui.horizontal(|ui| {
                    // Drag grip: drag the card to another place in the list.
                    let (g, gr) = ui.allocate_exact_size(vec2(14.0, 20.0), Sense::drag());
                    let hot = gr.hovered() || gr.dragged();
                    kit::icon(
                        ui.painter(),
                        kit::Ic::Grip,
                        g.center(),
                        st.metrics.icon,
                        if hot { r.text } else { r.text2 },
                    );
                    ui_state.record(format!("cue-grip:{id}.{}", c.n), g);
                    if gr.drag_started() {
                        ui.data_mut(|d| d.insert_temp(drag_id, c.n));
                    }
                    gr.on_hover_cursor(egui::CursorIcon::Grab)
                        .on_hover_text("Drag to reorder");
                    // A group's cue goes by its place in its lane, as on Perform.
                    let number = if lane == 0 {
                        c.n
                    } else {
                        group_dot(ui, theme::group_colour(st, lane), 10.0);
                        place[i]
                    };
                    kit::label(
                        ui,
                        st,
                        style::Role::Value,
                        kit::Tone::Text2,
                        number.to_string(),
                    );
                    kit::label(ui, st, style::Role::H3, kit::Tone::Text, &c.name);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if playing {
                            state_chip(ui, st, "Playing", true);
                        } else if queued {
                            state_chip(ui, st, "Queued", false);
                        }
                    });
                });
                // What the cue sets, one phrase per sequencer: "Seq #2 B · Grid #5 keep".
                let mut parts: Vec<String> = seqs
                    .iter()
                    .map(|&s| {
                        let names: &[&str] = if is_grid(s) {
                            &kabl_modules::builtins::PATTERN_NAMES
                        } else {
                            &seq::BANK_NAMES
                        };
                        let b = c.targets.iter().find(|t| t.0 == s).map(|t| t.1);
                        format!("{} {}", seq_name(s), b.map_or("keep", |b| names[b]))
                    })
                    .collect();
                if !c.macros.is_empty() {
                    parts.push(format!(
                        "{} macro{}",
                        c.macros.len(),
                        if c.macros.len() == 1 { "" } else { "s" }
                    ));
                }
                ui.add_space(2.0);
                kit::paragraph(
                    ui,
                    st,
                    style::Role::Label,
                    kit::Tone::Text2,
                    parts.join(" · "),
                );
                // A section's launch with its picks: how much of one launch it fills.
                if grouped && lane == 0 {
                    let (s, m) = cues::launch_counts(state, id, c.n);
                    kit::paragraph(
                        ui,
                        st,
                        style::Role::Label,
                        kit::Tone::Text2,
                        format!(
                            "seq {s}/{} · macro {m}/{}",
                            kabl_engine::patch_engine::MAX_TARGETS,
                            kabl_engine::morph::MAX_MACRO_TARGETS
                        ),
                    );
                }
                head.response.rect
            });
            let head = card.response.rect;
            cards.push((c.n, head));
            let resp = ui.interact(head, Id::new(("cue-card", id, c.n)), Sense::click());
            ui_state.record(format!("cue-card:{id}.{}", c.n), head);
            if resp.clicked() {
                open = if open == Some(c.n) { None } else { Some(c.n) };
            }
            if open == Some(c.n) {
                ui.add_space(st.sp(1));
                ui.horizontal(|ui| {
                    let mut typing = ui_state
                        .cue_rename
                        .as_ref()
                        .filter(|(i, n, _)| (*i, *n) == (id, c.n))
                        .map(|(_, _, t)| t.clone());
                    let ours = typing.is_some();
                    let w = (ui.available_width() - 150.0).max(100.0);
                    let (r, renamed) = name_field(ui, st, &mut typing, &c.name, "Name", w);
                    ui_state.record(format!("cue-name:{id}.{}", c.n), r.rect);
                    if let Some(name) = renamed {
                        edit = Some(Edit::Rename(c.n, name));
                    }
                    if ours || typing.is_some() {
                        ui_state.cue_rename = typing.map(|t| (id, c.n, t));
                    }
                    let r = ui
                        .add(kit::Button::new(st, "Capture").ghost().small())
                        .on_hover_text(cues::capture_hint(state, id, lane));
                    ui_state.record(format!("cue-capture:{id}.{}", c.n), r.rect);
                    if r.clicked() {
                        edit = Some(Edit::Capture(c.n));
                    }
                    let r = delete_button(ui, st);
                    ui_state.record(format!("cue-delete:{id}.{}", c.n), r.rect);
                    if r.clicked() {
                        edit = Some(Edit::Delete(c.n));
                    }
                });
                if grouped {
                    cue_row(ui, st, "Group", |ui| {
                        let w = ui.available_width();
                        let r = kit::dropdown(
                            ui,
                            st,
                            ("cue-group", id, c.n),
                            &lane_name(lane),
                            w,
                            |ui| {
                                for &g in &lanes {
                                    let r = kit::menu_item(ui, st, &lane_name(g), g == lane);
                                    ui_state
                                        .record(format!("cue-group-item:{id}.{}.{g}", c.n), r.rect);
                                    if r.clicked() {
                                        edit = Some(Edit::Group(c.n, g));
                                        ui.close();
                                    }
                                }
                            },
                        );
                        ui_state.record(format!("cue-group:{id}.{}", c.n), r.rect);
                    });
                }
                // A section picks one cue per part group ("keep" leaves the group alone); a cue that
                // would take the launch over its limits is shown but refused.
                let picked = cues::picks(state, id, c.n);
                for gr in groups.iter().filter(|_| lane == 0) {
                    let mine: Vec<usize> =
                        (0..all.len()).filter(|&j| group_of[j] == gr.g).collect();
                    let pick = picked.iter().find(|p| p.0 == gr.g).map(|p| p.1);
                    let title = |j: usize| format!("{}  {}", place[j], all[j].name);
                    let current = pick
                        .and_then(|p| mine.iter().find(|&&j| all[j].n == p))
                        .map_or_else(|| "keep".to_string(), |&j| title(j));
                    cue_row(ui, st, &gr.name, |ui| {
                        let w = ui.available_width();
                        let key = ("cue-pick", id, c.n, gr.g);
                        let r = kit::dropdown(ui, st, key, &current, w, |ui| {
                            let r = kit::menu_item(ui, st, "keep", pick.is_none())
                                .on_hover_text("This section leaves the group playing");
                            ui_state.record(
                                format!("cue-pick-item:{id}.{}.{}.keep", c.n, gr.g),
                                r.rect,
                            );
                            if r.clicked() {
                                edit = Some(Edit::Pick(c.n, gr.g, None));
                                ui.close();
                            }
                            for &j in &mine {
                                let p = all[j].n;
                                let fits =
                                    pick == Some(p) || cues::pick_fits(state, id, c.n, gr.g, p);
                                let text = if fits {
                                    title(j)
                                } else {
                                    format!(
                                        "{}: over {}+{}",
                                        title(j),
                                        kabl_engine::patch_engine::MAX_TARGETS,
                                        kabl_engine::morph::MAX_MACRO_TARGETS
                                    )
                                };
                                let r = kit::menu_item_tone(
                                    ui,
                                    st,
                                    &text,
                                    pick == Some(p),
                                    kit::Tone::Text,
                                    fits,
                                );
                                let r = if fits {
                                    r
                                } else {
                                    r.on_hover_text(format!(
                                        "With this pick the section's launch would set more than {} sequencers or {} macros",
                                        kabl_engine::patch_engine::MAX_TARGETS,
                                        kabl_engine::morph::MAX_MACRO_TARGETS
                                    ))
                                };
                                ui_state.record(
                                    format!("cue-pick-item:{id}.{}.{}.{p}", c.n, gr.g),
                                    r.rect,
                                );
                                if fits && r.clicked() {
                                    edit = Some(Edit::Pick(c.n, gr.g, Some(p)));
                                    ui.close();
                                }
                            }
                        });
                        ui_state.record(format!("cue-pick:{id}.{}.{}", c.n, gr.g), r.rect);
                    });
                }
                cue_row(ui, st, "Clock", |ui| {
                    let current = c.clock.map_or("choose clock".into(), |k| {
                        crate::names::rack_title(state, k)
                    });
                    let w = ui.available_width();
                    let r = kit::dropdown(ui, st, ("cue-clock", id, c.n), &current, w, |ui| {
                        for &k in &clocks {
                            if kit::menu_item(
                                ui,
                                st,
                                &crate::names::rack_title(state, k),
                                c.clock == Some(k),
                            )
                            .clicked()
                            {
                                edit = Some(Edit::Clock(c.n, k));
                                ui.close();
                            }
                        }
                    });
                    ui_state.record(format!("cue-clock:{id}.{}", c.n), r.rect);
                });
                cue_row(ui, st, "Launch", |ui| {
                    kit::segmented(ui, st, |ui| {
                        for (i, (t, name)) in banks::TIMINGS.iter().enumerate() {
                            let r = kit::seg(ui, st, name, c.timing == *t);
                            ui_state.record(format!("cue-timing:{id}.{}.{i}", c.n), r.rect);
                            if r.clicked() {
                                edit = Some(Edit::Timing(c.n, *t));
                            }
                        }
                    });
                });
                for &s in &seqs {
                    let grid = is_grid(s);
                    let label = crate::names::rack_title(state, s);
                    cue_row(ui, st, &label, |ui| {
                        let current = c.targets.iter().find(|t| t.0 == s).map(|t| t.1);
                        kit::segmented(ui, st, |ui| {
                            let r = kit::seg(ui, st, "Keep", current.is_none())
                                .on_hover_text("This cue leaves it playing");
                            ui_state.record(format!("cue-bank:{id}.{}.{s}.keep", c.n), r.rect);
                            if r.clicked() {
                                edit = Some(Edit::Target(c.n, s, None));
                            }
                            let names: &[&str] = if grid {
                                &kabl_modules::builtins::PATTERN_NAMES
                            } else {
                                &seq::BANK_NAMES
                            };
                            for (b, &name) in names.iter().enumerate() {
                                let hover = if grid {
                                    format!("Pattern {name}")
                                } else {
                                    banks::title(state, s, b)
                                };
                                let r =
                                    kit::seg(ui, st, name, current == Some(b)).on_hover_text(hover);
                                ui_state.record(format!("cue-bank:{id}.{}.{s}.{b}", c.n), r.rect);
                                if r.clicked() {
                                    edit = Some(Edit::Target(c.n, s, Some(b)));
                                }
                            }
                        });
                    });
                }
                if !macro_mods.is_empty() {
                    for &mm in &macro_mods {
                        for k in cues::active_macros(state, mm) {
                            let set = c.macros.iter().find(|t| (t.0, t.1) == (mm, k)).map(|t| t.2);
                            let name = state
                                .label(mm, &format!("name.m{}", k + 1))
                                .map_or_else(|| format!("m{}", k + 1), str::to_string);
                            cue_row(ui, st, &name, |ui| {
                                let mut on = set.is_some();
                                let r = kit::g4::checkbox(ui, st, &mut on, "")
                                    .on_hover_text("Tick to set a target for this macro");
                                ui_state.record(format!("cue-macro:{id}.{}.{mm}.{k}", c.n), r.rect);
                                if r.clicked() {
                                    let v = set.is_none().then(|| ui_state.macro_now(state, mm, k));
                                    edit = Some(Edit::Macro(c.n, mm, k, v));
                                }
                                if let Some(v) = set {
                                    let mut x = f64::from(v);
                                    let readout = format!("{v:.2}");
                                    let d = kit::slider(ui, st, &mut x, 0.0..=1.0, None, &readout);
                                    ui_state.record(
                                        format!("cue-macro-value:{id}.{}.{mm}.{k}", c.n),
                                        d.rect,
                                    );
                                    if d.changed() {
                                        edit = Some(Edit::Macro(c.n, mm, k, Some(x as f32)));
                                    }
                                }
                            });
                        }
                    }
                    cue_row(ui, st, "Morph", |ui| {
                        let mut beats = f64::from(c.morph_beats);
                        let readout = cues::morph_readout(c.morph_beats);
                        let w = ui.available_width() - 110.0;
                        ui.allocate_ui(vec2(w.max(80.0), st.metrics.slider_h), |ui| {
                        let d = kit::slider(
                            ui,
                            st,
                            &mut beats,
                            0.0..=f64::from(cues::MAX_MORPH_BEATS),
                            Some(0.5),
                            &readout,
                        )
                        .on_hover_text(
                            "Time the macros take to reach this cue's values on a click; 0 uses the default. A double-click jumps",
                        );
                        ui_state.record(format!("cue-morph:{id}.{}", c.n), d.rect);
                        if d.changed() {
                            edit = Some(Edit::Morph(c.n, beats as f32));
                        }
                    });
                        let r = ui
                            .add(kit::Button::new(st, "Store macros").ghost().small())
                            .on_hover_text("Set every macro to where it is now");
                        ui_state.record(format!("cue-store-macros:{id}.{}", c.n), r.rect);
                        if r.clicked() {
                            edit = Some(Edit::StoreMacros(c.n));
                        }
                    });
                }
            }
            ui.add_space(st.sp(2));
        }
    }
    ui.data_mut(|d| d.insert_temp(open_id, open));
    // While a grip is dragged: an accent line where the cue lands; the release moves it.
    if let Some(from) = dragging {
        let (pos, released, held, esc) = ui.input(|i| {
            (
                i.pointer.latest_pos(),
                i.pointer.any_released(),
                i.pointer.any_down(),
                i.key_pressed(egui::Key::Escape),
            )
        });
        let target = pos.and_then(|p| {
            cards
                .iter()
                .find(|(_, rc)| p.y < rc.bottom())
                .or(cards.last())
                .copied()
        });
        let from_i = cards.iter().position(|c| c.0 == from);
        if let (Some((to, rc)), Some(fi)) = (target, from_i) {
            let down = cards.iter().position(|c| c.0 == to).unwrap_or(fi) > fi;
            let y = if down {
                rc.bottom() + 3.0
            } else {
                rc.top() - 3.0
            };
            if to != from {
                ui.painter()
                    .hline(rc.x_range(), y, Stroke::new(2.0, r.accent));
            }
            if released {
                edit = Some(Edit::Move(from, to));
            }
        }
        if released || !held || esc {
            ui.data_mut(|d| d.remove::<usize>(drag_id));
        }
        ui.ctx().request_repaint();
    }
    // With groups, each lane's heading adds to it instead.
    if !grouped {
        ui.add_space(st.sp(1));
        let w = ui.available_width();
        let r = ui.add(
            kit::Button::new(st, "Add cue from what plays")
                .icon(kit::Ic::Plus)
                .g4(32.0)
                .min_width(w)
                .enabled(all.len() < kabl_modules::builtins::CUES),
        );
        ui_state.record(format!("cue-add:{id}"), r.rect);
        if r.clicked() {
            edit = Some(Edit::Add(0));
        }
    }
    ui.add_space(st.sp(2));
    kit::paragraph(
        ui,
        st,
        style::Role::Label,
        kit::Tone::Text2,
        "A cue picks a bank for every sequencer and launches them together.",
    );
    ui.add_space(st.sp(3));
    let all_n: Vec<usize> = all.iter().map(|c| c.n).collect();
    let playing = |s: ModuleId| playing_now.get(&s).copied().unwrap_or(0);
    match edit {
        Some(Edit::Add(g)) => {
            let (banks, macros) =
                cues::from_what_plays(editor.state(), id, g, &playing, &|s, m, k| {
                    ui_state.macro_now(s, m, k)
                });
            if g != 0 && banks.is_empty() && macros.is_empty() {
                // The group owns nothing yet: ask which sequencers its first cue plays.
                include = Some((g, Vec::new()));
            } else {
                cues::add_to(editor, id, g, &banks, &macros);
            }
        }
        Some(Edit::Include(g, chosen)) => {
            let banks: Vec<_> = chosen.iter().map(|&s| (s, playing(s))).collect();
            cues::add_to(editor, id, g, &banks, &[]);
            include = None;
        }
        Some(Edit::AddGroup) => {
            cues::add_group(editor, id);
        }
        Some(Edit::RenameGroup(g, t)) => cues::rename_group(editor, id, g, &t),
        Some(Edit::DeleteGroup(g)) => {
            cues::delete_group(editor, id, g);
            include = include.filter(|i| i.0 != g);
        }
        Some(Edit::Group(n, g)) => cues::set_group(editor, id, n, g),
        Some(Edit::Pick(n, g, p)) => cues::set_pick(editor, id, n, g, p),
        Some(Edit::Delete(n)) => {
            cues::delete(editor, id, n);
            // A cue added later under the same number must not inherit the deleted one's state.
            for map in [&mut ui_state.cue_active, &mut ui_state.cue_back] {
                map.retain(|&(m, _), a| m != id || a.n != n);
            }
        }
        Some(Edit::Move(from, to)) => {
            // The open card and the last launched cue follow their cue.
            let moves = cues::reorder(editor, id, from, to);
            let follow = |n: usize| moves.iter().find(|m| m.0 == n).map_or(n, |m| m.1);
            if let Some(l) = ui_state.last_cue.get_mut(&id) {
                *l = follow(*l);
            }
            for map in [&mut ui_state.cue_active, &mut ui_state.cue_back] {
                for (_, a) in map.iter_mut().filter(|(k, _)| k.0 == id) {
                    a.n = follow(a.n);
                }
            }
            let open: Option<usize> = ui.data(|d| d.get_temp(open_id)).flatten();
            ui.data_mut(|d| d.insert_temp(open_id, open.map(follow)));
        }
        Some(Edit::Capture(n)) => cues::capture(editor, id, n, &playing, &|s, m, k| {
            ui_state.macro_now(s, m, k)
        }),
        Some(Edit::Clock(n, k)) => cues::set_clock(editor, id, n, k),
        Some(Edit::Timing(n, t)) => cues::set_timing(editor, id, n, t),
        Some(Edit::TimingAll(t)) => {
            for n in all_n {
                cues::set_timing(editor, id, n, t);
            }
        }
        Some(Edit::Target(n, s, b)) => cues::set_target(editor, id, n, s, b),
        Some(Edit::Rename(n, t)) => cues::rename(editor, id, n, &t),
        Some(Edit::Macro(n, m, k, v)) => cues::set_macro(editor, id, n, m, k, v),
        Some(Edit::Morph(n, b)) => cues::set_morph(editor, id, n, b),
        Some(Edit::StoreMacros(n)) => {
            let state = editor.state().clone();
            cues::store_macros(editor, id, n, &|m, k| ui_state.macro_now(&state, m, k));
        }
        None => {}
    }
    ui.data_mut(|d| d.insert_temp(include_id, include));
}

/// A name field that keeps the text being typed in `typing` and, once it loses focus, returns
/// the new name if it differs from `was`.
fn name_field(
    ui: &mut egui::Ui,
    st: &Style,
    typing: &mut Option<String>,
    was: &str,
    hint: &str,
    w: f32,
) -> (egui::Response, Option<String>) {
    let mut name = typing.clone().unwrap_or_else(|| was.to_owned());
    let r = kit::field(ui, st, &mut name, hint, None, Some(w));
    if r.changed() {
        *typing = Some(name.clone());
    }
    if !r.lost_focus() {
        return (r, None);
    }
    *typing = None;
    (r, (name != was).then_some(name))
}

fn delete_button(ui: &mut egui::Ui, st: &Style) -> egui::Response {
    ui.add(
        kit::Button::new(st, "Delete")
            .ghost()
            .small()
            .tone(kit::Tone::Bad),
    )
}

/// A cue group's colour dot, centred in a slot `h` tall so it lines up with the row's widgets.
fn group_dot(ui: &mut egui::Ui, col: Color32, h: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(10.0, h), Sense::hover());
    ui.painter().circle_filled(r.center(), 4.0, col);
}
