# Slots in the host

The plugin offers 1024 host-automatable slots. Slots 1 to 16 keep the parameter IDs of the 16-slot builds, so projects saved with those builds find their lanes. Parameter IDs, saved state and automation do not depend on slot names.

## Names

A bound slot is named after its target, `Slot 3: Ladder #4 Cutoff` (module as the drawer titles it, then the param's label), and an unbound slot is `Slot 3`. When a binding changes, the plugin renames the slot and asks the host to rescan parameter info (`clap_host_params.rescan(CLAP_PARAM_RESCAN_INFO)`; the VST3 build relays it as a title change, and REAPER 7.86 shows the new name at once). Names longer than CLAP's 256-byte buffer are cut on a character boundary.

### Custom names

Right-click a control and choose "Rename for DAW…" to give it a short name of at most 128 bytes. The host then shows its slot as `Slot 3: Bass cut`. The name belongs to the control, not to the slot: it is saved with the patch (the module label `daw.<param>`), follows the control's slot, goes away with its module, and is one undo step. Renaming never changes a binding. An empty name gives back the automatic one. When two shown slots have the same custom name, the later ones read `Bass cut (2)`, `Bass cut (3)` in the host only; kabl shows the name as typed, in the control drawer ("DAW name: …") and in "Automation slots". A control whose category is off keeps its name and shows it again when the category is turned back on.

## Exposed to DAW

Each patch has an "Exposed to DAW" setting, next to "Automation slots" in the plugin window. It decides which controls get a slot. There are four categories, filled in this order:

| Category | Default |
| --- | --- |
| Pinned controls and macros | on |
| Module face controls | on |
| Advanced controls | off |
| Sequencer and cue controls | off |

## Sticky slots

- A control keeps its slot number for as long as it has one.
- A new control (a module added to the patch, a category turned on, a control pinned into an exposed category) takes the first slot that has never been used.
- A slot that had a control (retired when its module was removed or unassigned by hand, or hidden because its category is off) is never given to another control automatically. Host automation recorded on it therefore never starts moving a different control.
- Turning a category off hides its slots; turning it back on shows the same slot numbers again.
- A control in an exposed category that has no slot (no never-used slot was left, or it was unassigned by hand) is counted in the "Exposed to DAW" menu when "Free hidden slots…" would give it one; a control whose name is too long for a slot is not.
- A control the host cannot see (its category is off, or it has no slot) says so in the plugin's control drawer when it is selected: "Not exposed to DAW (reason), check Exposed to DAW". The link opens the "Exposed to DAW" menu. The standalone app has no host and never shows it.

A state saved before this setting existed loads with the same 16 bindings, and every other slot is empty. Its setting is the default plus every category its lanes need, so every lane keeps playing. Its unbound slots among the first 16 count as used, so a host envelope on one stays inert.

## Hidden slots

Slots that have no control, or whose category is off, carry `CLAP_PARAM_IS_HIDDEN`. Whenever that changes, the plugin asks the host to rescan parameter info. The slots are one flat list with no submenu. In REAPER 7.86:

- the generic FX parameter view ("UI" button) leaves hidden slots out;
- the "Show track envelope" menu still lists every hidden slot, greyed out, in slot order; slots fill from the lowest number, so the bound ones sit near the top and the rest needs scrolling;
- `TrackFX_GetNumParams` still counts all 1029 parameters.

The VST3 build carries the same state as `kIsHidden`, which it updates on every rescan (a state load, a binding or category change) and announces with `kParamTitlesChanged`. REAPER 7.86's generic view of the VST3 build ignores that flag and lists every slot, hidden or not, even when the slot is also read-only and not automatable. In REAPER, only the CLAP build hides slots.

"Free hidden slots…" makes every hidden slot never-used again, so the controls with no slot can take them. Host automation on a freed slot will then move a different control, so the button first shows a warning and acts only after a second click.
