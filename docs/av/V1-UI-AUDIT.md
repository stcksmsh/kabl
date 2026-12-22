# UI audit of kabl as it is today (V1), before two planes and pillars

Captured from commit `c7d7dbf6` (V1 at `14fe0696` plus two CI workflow files) with `tools/examples/chrome_capture.rs`: 43 scenes at 1440x900, 1280x800 and 1180x680, dark and light, plus the shipped sounds *Acid Line* and *Balcony*. I judged from the pictures and opened the code only to explain what I saw; those places say "code".
Captures are named `scene__theme__size`; `acid/` and `balcony/` mean that sound was loaded. Pictures of the main findings are `01` to `12` (kept outside the repository).
Tags: **[V1]** fix now, **[V2]** the two planes force it, **[either]** worth it now and needed later.

## The five that matter most

1. **The first sounds people open are unreadable.** *Acid Line*, the first Groove in the list, opens at 50 % zoom with no knob, jack or value text, and with its Output off the right edge (`01`).
   At 1180x680 the first-run rack is at 53 %, also nameless, while its card tells you to turn "Cutoff" (`02`). Two planes make every rack wider and every zoom lower.
2. **Text talks about things the user cannot see.** Routing lists "Seq (1)" and "VCA (1)", but panels carry no numbers and those modules sit inside a composite. Cables into DRUM KIT are tagged "Drum Grid" (`03`, `04`).
   Concept D relies on tags that name the far end. With today's naming those tags would mislead.
3. **Perform is two thirds empty and its controls stay small.** At 1280x800 *Acid Line* ends at y=278 of 778 (`05`). In a piece with cues, the pads are 85x86 px above about 345 px of blank panel.
   This is the live screen, and it is where pillars and the picture are supposed to go.
4. **Composites look broken and speak another language.** Every factory composite says "Repair" (code: it means "has no artwork"), free jacks lose their signal colour, and a folded one sends all its cables out of a single point (`03`, `09`).
   A pillar is also one frame standing for more inside, so it would inherit all of this.
5. **Colour carries too many meanings.** Amber is audio cable, knob value, selection, playing and Save. Teal is CV, modulation and, in Perform, playing. The first lesson says "the teal arc is the envelope", but that arc is blue (`06`).
   V2 adds pink and amber as the names of the planes. There is no room left for amber.

## Touch up (small, safe)

1. **First-run text names the wrong colour** [V1]. `first-run-knob__dark__1440x900`, card and Cutoff ring (`06`). The envelope's arc and cable are blue; the short teal arc is the macro. Code: a cable's colour follows its number, so no text can rely on it. It misteaches on step 2. Fix: say "the arc from ADSR", and light that cable.
2. **Toasts split at any colon** [V1]. `learn-step`, `learn-perform` (`07`): `opened "Recipe` / `Filter Movement"`, and `(stopped` / `press Start)`. It reads like an error. Fix: pass title and detail separately instead of cutting the string.
3. **Toasts cover the panels a lesson is about** [V1]. `learn-step__dark__1440x900`: 380 px wide, over the names VCA and OUTPUT (`07`). Fix: no toast when a lesson opens its own patch; otherwise bottom right.
4. **The lesson's step counter is the smallest text in the drawer** [V1]. "Step 1 of 5" and the summary have 9 px of ink including descenders (roughly a 9 px font); the body has 13. Fix: the size and progress marks of the first-run card, which does this well.
5. **Clock values run into its buttons** [V1]. `drum-kit-rack__dark__1440x900` (`12`): "120 bpm" and "0 %" are cut by the top edge of Stop and Restart. Fix: move the buttons down; there is about 70 px free below.
6. **Status bar meter is cut** [V1]. Every capture (`12`): the upper of the two bars shows about 5 px, the lower 7. Fix: centre the pair in the bar.
7. **Rail runs through the empty-rack message** [V1]. `empty__dark__1440x900` (`12`): the rail cuts the feet of "Empty rack" and boxes the line under it. This is the first screen of a new sound. Fix: a plain plate behind the text, or place it inside a row.
8. **"More controls" does not dim the whole window** [V1]. `more-controls__dark__1440x900`: a 12 px strip stays undimmed around the window, and cuts across the top of Save and the status bar. Fix: draw the shade over the full window.
9. **"Add module" becomes a bare magnifier at 1280 and below** [either]. `rack__dark__1280x800` (`11`). A magnifier says "search". Fix: use a plus.
10. **One icon, two jobs** [V1]. The same target glyph is "Cables: Focus" in the top bar and "Zoom to the selected module" at the end of the right rail, and Inspect's crosshair is a near twin. Fix: a distinct zoom-to icon.
11. **Two signs for favourites** [V1]. `sounds`: stars on the rows, a heart in the top bar, for the same list. Fix: a star in both.
12. **Raw values and internal names** [V1]. "Restart 0 | 1" (`more-controls`), "unlocked · ..." on Delay, "Look B" and "Preview labels_on_art" (`settings`), `cutoff_hz` and `kabl-1-1-1` (`design-page`, `composites`). Fix: On/Off, whole words; move developer switches out.
13. **Face designer list spills over its column** [V1]. `design-page__dark__1440x900` (`12`): "placed" chips cross the column edge by up to 25 px, rows are centred at different indents, and "x y w h" are tucked under their fields. Fix: left-align the names, chips on the right.
14. **First-run steps end in "Next"** [V1]. `first-run-sounds`: step 4 of 4 still offers Next. Fix: "Done", or make "Sounds" the button.
15. **"Load sound" and "Open in rack" cannot be told apart** [V1]. `sounds`: stacked and equal in width; code: both load, the second also switches to the rack. "Add as part" is greyed with the reason only on hover. Fix: one Load that goes to the rack; print the reason.

## Replace (a part that should be redone)

1. **Zoomed-out rack: hide and cut** [either]. `acid/error` and `balcony/error` at 1440x900, `first-run__dark__1180x680` (`01`, `02`). Values vanish below 86 % zoom and all names below 55 % (code), and automatic fit stops at 50 % even when the rack does not fit. The knobs remain but cannot be used knowingly. Native panels hide text while composites keep theirs at 5 px ink height ("IN Clock", `balcony`).
   Direction: open at a readable zoom on the part that matters instead of fitting everything, and make "overview" a real mode with big names, no knobs, and a click to land.
2. **Row layout wastes width, then overflows** [either]. *Acid Line*: rows 1 and 2 end at x=449 and 569 while rows 3 and 4 pass 1396. First run: nothing right of x=855 of 1396. Wasted space above is what forces 50 % below. Direction: wrap rows to the window for shipped sounds, then hand-check the first ten people meet. Pillars need rows that pack around fixed things anyway.
3. **Jack names lie under their own cables** [either]. `rack__dark__1440x900` (`10`): with inputs stacked over outputs, the cable of the upper jack hangs across the name of the lower one ("Out", "LP"). The design notes put the label above the jack precisely to avoid this. Direction: offset the second row by half a step, or put its names below; draw names above cables.
4. **Cable tags** [either]. `first-run__dark__1440x900` (`06`): the "Macros" tag covers the filter's In jack completely; `acid/error`: "Sequencer (1)" twice on Clock, "Macros" loose over the rail. Clock in `balcony` is a bundle of short unnamed ends. Direction: one tag per jack, in a reserved strip on the rail, "to 6 places" when many. These are concept D's eyelets, so build them once.
5. **Composite face header and jacks** [either]. `drum-kit-rack`, `sequenced-part-rack`, `analog-voice-face` (`03`). "Repair" and "Inspect internals" are always shown; the name is white and plain where modules are coloured and monospaced; free jacks are black; "IN Clock", "Out", "Pitch out" and "OUT Kick" are four spellings for two directions. Direction: the native panel frame, coloured rings, outputs on a plate, a small "open" icon, Repair only when something is broken.
6. **Long number strips as selectors** [V1]. `sequenced-part-rack__dark__1280x800`: Steps is 32 numbers in 580 px, 18 px each, and Unison 16. Zoomed out they become an empty bar with an amber dot. Direction: a stepped knob or a number field.
7. **Settings popover** [V1]. `settings__dark__1180x680` and `1280x800` (`08`): one 260 px list that covers Save. At 1280x800 "About" is cut; at 1180x680 every row after "Set up macro knobs" is below the window, and I found no scrolling in the code. Theme takes two controls whose link is not explained. Direction: a proper window with Look, Cables, Controllers, Audio and MIDI. V2 adds displays and picture settings.
8. **Perform card headers** [V1]. `perform`: every macro has its own "?" and "..." button, 35x28 px each: eight buttons brighter than the knob names, on a screen for playing. Pinned cards (`perform-face-pin`) always show "Clear" next to the CC number and cut their source ("from Sequ..."). Direction: one Edit switch for the page; nothing but playable controls outside it.
9. **"Why no sound?"** [V1]. `names-why-no-sound`: the answer ("Nothing is plugged into Output") appears about 150 px below the button in 13 px text, next to "No module selected.", and nothing is marked in the rack. A good idea, hidden. Direction: put it by the meter in the status bar, ring the Output jack, offer to fix it.

## Rethink (a model or flow that is wrong, or will not survive)

1. **The name of a thing** [either]. Rack: "MIXER", several times over. Routing: "Mixer (1)". Tag: "Sequencer (1)". Drawer: "Seq". Perform pin: "Mixer (2) · Level 1 · from Sequ...". Four naming schemes, and none is on the panel. With two planes the name is the only link when the other end is hidden. Direction: one name per instance ("Bass filter"), printed on the panel, used everywhere; a composite answers for its insides.
2. **Routing as a flat list** [V2 forces it]. `balcony/drawer` (`04`): 109 rows of 44 px, about 4,800 px to scroll, in creation order, mixing visible cables with ones inside composites. *Acid Line* has 62. Direction: start from the selection (what comes in, what goes out), then by module; crossing wires first in V2.
3. **The drawer: five tabs, one of which is everything** [V2 forces it]. The Routing tab turns into the cable list, a knob's routes, a cable's pattern, the sequencer editor, the cue editor or Explain, depending on the last click (`drawer`, `cable-routes-drawer`, `cable-pattern-editor`, `seq-pattern-editor`, `cues-editor`, `explain`). The right rail repeats the same five tabs as unlabelled icons 20 px away. Picture nodes will need the same place. Direction: "Selected thing" is the drawer; Learn, Help and Compare move out; keep the tabs or the rail, not both.
4. **Perform as a page of cards** [V2 forces it]. `acid/perform`, `perform` (`05`): cards have fixed sizes and stop where they stop. The wider the window, the emptier the page: 68 % of the height at 1280x800 for *Acid Line*, and the cue panel is 77 % blank at 1440x900. Direction: pads and knobs that grow to fill the page, laid out for a hand and a dark room, with a reserved area for the picture.
5. **What the colours mean** [V2 forces it]. See finding 5. Also: the cue that plays is amber in the rack (`cues-face`) and the drawer (`cues-editor`) but teal in Perform; an arc is teal with one source and takes the cable's colour with two (`rack`, `cable-routes-rest`). Direction: decide on paper first: signal types, value, selection, "live now", plane. Give selection a colour that no signal uses; do not name the sound plane amber.
6. **The top bar has no room for the planes** [V2 forces it]. `rack__dark__1280x800` (`11`): at 1280 the zoom buttons and the Add field are already gone. Concept D needs about 350 px more for Sound / Both / Picture and `V`, plus the "Behind" slider, and drew it only at 1440. Direction: move cable view and zoom to a corner of the canvas, where they act; let the plane switch have the bar.
7. **Cables as the main picture of a big patch** [V2 forces it]. `acid/error`, `balcony/error` (`01`): most cables are the same amber, span up to four rows and cross knobs and values. Cables fade over panels, which helps with 8 modules and not with 30. Concept D puts a second set of wires behind this. Direction: at overview draw one line between modules, not one per jack; full cables only for the selection. The Focus mode is most of the way there; consider it the default above some size.
8. **A folded box with everything on one point** [V2 forces it]. `face-compact__dark__1440x900` (`09`): about ten cables of all types leave one unnamed dot and fan over the row below. Direction: a folded face keeps one named jack per signal type. Decide this before the pillar's side band is built.
9. **First minute** [either]. `first-run__dark__1440x900`: a new user meets ten modules, more than a dozen cables, short cut-off cable ends and a card in the far corner, more than 500 px from the knob it describes. The macros it asks for later are at the bottom edge. Direction: open in Perform or on one enlarged module, show the rack second. V2's first minute (a line you can drag) could simply replace this.

## Good, and must not be broken

- **Module faces at 90 % and above.** Name, live curve, knobs, values, jacks, always in that order. The filter and envelope drawings explain themselves (`rack`).
- **The modulation ring and value pill**, and the route editor behind them: base, range, sources with amounts (`cable-routes-drawer`). It is the model for V2's crossing wires.
- **Explain** (`explain`): plain sentence, range, what moves it, signal path. Best screen for a beginner.
- **Sounds** (`sounds-preview`): preview with waveform, macro names in the list, calm density. It holds up at 1180x680.
- **The sequencer editor** (`seq-pattern-editor`): reads at a glance at all three sizes.
- **First-run card**: four short steps, skippable, output and MIDI choice where they are needed. Only its text and surroundings need work.
- **File browser and dialogs** (`file-open`, `file-save`, `dlg-unsaved`, `dlg-save-as`): clear titles, one main button, safe wording.
- **Light theme**: complete in all three main scenes. I found no text that is lost only in light.
- **Short names** ("Atk", "Lv 1", "PW") when panels shrink: a sound idea that just stops too early.

## Not captured or not checked

- Nothing was operated by hand: no dragging, hover, tooltips, keyboard, scrolling or motion. Step counts and "cannot scroll" are inferred from pictures and code.
- The capture tool feeds in the meter level, "KeyStep", CPU, tempo, queued cues, the selected filter and one fake error, so I did not judge them. Its "Acid Line" in the `rack` scenes is a small demo patch, not the shipped sound; `acid/` is the shipped one.
- The standalone's real status bar (Diagnostics, Log, Retry audio, output choice) and the plugin inside a host are not in these captures.
- `learn-perform` shows Perform docked under the rack because the tool sets it; the Perform button opens the full view. Docked, the cue pads the lesson asks for are cut by the window at 1440x900.
- `learn-step__dark__1180x680` has no lesson drawer. The tool starts the lesson after the small window closes the drawer; I could not tell whether a user can hit this.
- Only two shipped sounds were opened. How many of the 129 also land on the 50 % floor is worth counting.
- Text sizes are ink heights measured in the pictures. High-density screens and contrast ratios were not measured. `docs/confusions.md` is still empty, so every "misreads" is my judgement, not a recorded user.
