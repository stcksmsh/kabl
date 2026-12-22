# kabl 1.0 owner acceptance checklist

One sitting, about an hour and a half, run alone: standalone (20 min), REAPER (15), bank (10), code and look (10), D01-D12 (5), lessons and composites (20), Linux install (5), then the Kosta-only items (MIDI controller, DAW, Windows) as time allows.
Tick each box when the expected result happens; note anything off next to the item.

## 1. Install and first run
- [ ] Install the release build (or `cargo build --release`) with a clean config dir and launch `kabl-ui`. Pluck line is already playing by itself, with the Start card (lesson 00, "STEP 1 OF 4") at the bottom right. There is no key press to wait for.
- [ ] On the Start card press Next through the steps (Skip or Esc closes it): turn the Cutoff knob, drag the Brightness or Space macro, open Sounds. Relaunch: the Start card does not return.
- [ ] In lesson 00's first step, pick your audio output and MIDI input in the Sound-check strip; the strip's meter moves with Pluck line. Quit and relaunch: both are reopened without asking. Unplug the controller and relaunch: no error, and it connects when plugged back in.

## 2. Standalone
- [ ] Pick your audio device in the status-bar output dropdown, then click Retry audio. Sound plays through it with no crackle. (There is no buffer-size control in the UI; the buffer is set only with the `--frames` command-line flag.)
- [ ] Plug in the MIDI controller. It is listed; keys sound; pitch bend and mod wheel move the sound; a mapped knob moves a control.
- [ ] Rack: add a module from the browser, drag a cable between two ports, delete the cable. Edits show at once and the patch stays audible.
- [ ] Perform view: switch to it, turn a macro, click a cue pad on the Cues card. Sound changes smoothly, no clicks.
- [ ] Sounds browser: search a word (for example "pluck"), click a result. Preview is audible at once; leaving the browser stops it with no stuck note.
- [ ] Load a sound, change a knob, Save As a new name. Reopen it from Sounds: the change is there and the factory file is unchanged.
- [ ] Save, quit, relaunch, open. The patch restores exactly (knobs, cables, cues).
- [ ] Recovery: while playing, disable the audio device, then press Retry audio. Sound returns, held notes do not stick, no crash.
- [ ] Edit, then quit without saving. The unsaved-changes prompt appears and Cancel keeps the patch.

## 3. REAPER plugin
- [ ] Rescan plugins and load kabl as an instrument on a track. The GUI opens and the track sounds on MIDI input.
- [ ] With a clean config folder, the first plugin instance shows the Start card once, silent: it starts no transport, preview or note. A second instance, or the standalone app afterwards, shows none.
- [ ] Automation: arm a kabl parameter for write, move a knob, play back. The knob follows the envelope and a bounce repeats.
- [ ] Save the project, close, reopen. Patch, knob values and automation return identically.
- [ ] Sounds browser in the plugin: search and click a sound. Preview is audible and stops when you leave; the project sound is unaffected.
- [ ] Play a dense preset for one minute. No xruns, CPU well under half a core, no GUI freeze.
- [ ] Run the transport and change tempo. Tempo-synced modules keep time.

## 4. Factory bank
- [ ] Piece presets: play Lichen (flagship; sweep the Focus macro, m5) and Laundromat. Both sound finished and musical; macros move them meaningfully.
- [ ] Spot-check two more Pieces (for example Balcony, Pawn Shop). Each plays without edits.
- [ ] Voice: play Sock Puppet and Maw. FX: play Temple Bowl and Updraft. Each is distinct and usable, and its macros work.
- [ ] Sounds filters show Piece, Voice and FX as separate groups.

## 5. Code modules and SDK
- [ ] Add a code module (for example `demo.bitfilter`). It loads, processes audio and shows its controls.
- [ ] Add many instances. Past the fuel budget the overrunning module goes quiet (a short fade) instead of glitching the engine, and comes back by itself when the load drops; the rest of the patch keeps playing. A crashed module stays silent until you reset or reload it. There is no toast for either.
- [ ] Follow the SDK quick start (`sdk/SDK.md`): build and install a package, then load it. It appears in the browser and runs.

## 6. Look
- [ ] Look B is the default skin: readable and consistent across Rack, Perform and Sounds.
- [ ] Theme setting: System, Light and Dark each apply at once and survive restart.
- [ ] Perform view uses the teal accent; the teal accent is on the macro arcs, play button and the playing cue pad; with part groups each group has its own colour on its row's dot and on its sequences, and sequences no group owns are grey.
- [ ] Settings gear, cable palette: skin default plus 4 palettes each recolor cables at once. Note your answer: should sequencer gate faders follow the palette?

## 7. Accessibility
- [ ] With Orca or an AccessKit inspector, focus tabs, knobs, buttons and the Sounds list. Each has a spoken name and role, not "unnamed"; tab order is sensible.

## 8. D01-D12 (definitions: docs/PRODUCT-PLAN.md)
- [ ] D01 Find, play, modify and save a sound: section 2 Sounds and save items.
- [ ] D02 Understand what a musical control changes: open a macro; its explanation matches what it does.
- [ ] D03 Diagnose by listening inside a patch: use signal inspection on a silent patch; it points at the break.
- [ ] D04 Turn controls without rebuilding the graph: sweep knobs while playing; no dropouts or zipper noise.
- [ ] D05 Recover audio: section 2 recovery item.
- [ ] D06 Correct expressive MIDI and timing: bend, wheel and channels behave; timing steady at two buffer sizes (relaunch with `--frames`, for example `--frames 128` and `--frames 512`).
- [ ] D07 Play and reopen as a REAPER instrument: section 3 load, save and restore.
- [ ] D08 Automate and sync in REAPER: section 3 automation and tempo items.
- [ ] D09 Package a patch as a reusable module: group modules into a composite, duplicate, save, reload; sound is identical.
- [ ] D10 Custom light/dark module panels: open a module with a custom panel in both themes; every control is reachable.
- [ ] D11 Bounded custom-code modules: section 5 overrun item.
- [ ] D12 Creator SDK and portable packages: section 5 SDK item.

## 9. Learn tab: lessons 00 to 8
Open the Learn tab in the drawer ("Lessons"); each lesson opens in its own patch and your patch is kept. A step ticks itself when you do what it asks; Next skips a step.
- [ ] Lesson 00 "Start here" (the Start card on first run): Hear it, Turn this knob (Cutoff), Try a macro (Brightness or Space), Find more sounds (open Sounds). Each step ticks when done.
- [ ] Lesson 1 "Find and play sounds": preview with the row play button in Sounds (nothing in the patch changes), open Glass Elevator from the Keys shelf with Open, play notes (keys A to K), star it, turn Tine, Ring, Tremolo or Space on Perform, then Save As "My first variation". It appears under Your Sounds.
- [ ] Lesson 2 "Change sounds": press ? on the Sustain card on Perform (Explain names the ADSR Envelope); turn the pluck into a pad; right-click SVF Filter, Pin to Perform, Cutoff: a Cutoff card appears on Perform; Save As.
- [ ] Lesson 3 "Signal flow": inspect the VA Oscillator out then the VCA out (the inspector shows buzzy then darker); drag the cable from the VCA to the Output off and play: silence; press Why no sound? (it points at the break); Ctrl+Z restores the cable and the sound.
- [ ] Lesson 4 "Build a voice" (Init Keyboard): remove the four voice modules, rebuild a drone, then notes that start and stop (VCA, ADSR Envelope), then a filter the envelope moves; insert Analog Voice from the Composites filter and press Inspect internals. Each step ticks when done.
- [ ] Lesson 5 "Movement": add a Clock and a Sequencer (the voice plays on its own), shorten the Sequencer's Length, add an LFO on the filter cutoff, add a Divider and turn up Swing, then insert Sequenced Part and press Inspect internals. Each step ticks when done.
- [ ] Lesson 7 "Reusable modules": encapsulate the voice as My voice, add the two controls, play it from its face, publish a version, then insert Tone Stage from the library and press Inspect internals. Each step ticks when done.
- [ ] Lesson 6 "Perform" (Cue Macros): open Perform, press the play button on the Transport card, turn Brightness, Space or Width on the Macros card; press Chorus on the Cues card (the chip says "Next bar", the Next label and beat dots count down, then the pad fills and "Now Chorus" shows; macros glide over eight beats); set macros and use the Cues card's "..." menu "Store macros into Chorus"; launch Verse then Chorus (it morphs to your values). Standalone: press Record, launch a cue, press Stop; a WAV is written to the folder shown next to Record.
- [ ] Lesson 6, Learn on a macro card with a MIDI controller (Kosta only: needs a controller): turn a knob; the macro follows it and its chip shows the CC number. Without a controller, Next skips the step.
- [ ] Perform page, flat cue list (a patch without part groups, for example Cue Macros): the Cues card has one row, "Sections", with a pad per cue and no other rows. Click a pad: it waits for the bar, shows "Queued" with a bar filling along its foot, then "Playing" (filled) and the header reads "Now <cue>". Double-click a pad: the macros jump with no morph.
- [ ] Migration of old cue patches: open a patch saved before part groups existed (Cue Macros and Grid Cues are shipped patches saved before groups). It shows only the Sections row, every cue launches as before and the sound is unchanged.
- [ ] Part groups: select the cues module, open its editor in the Routing drawer, press "Add group" and name it (for example "Drums"); the group's lane appears on Perform below Sections, empty until it has cues. In the group, press "Add cue", tick at least one sequencer and press "Add cue" in the prompt: a pad appears in the group's lane, named with its number (for example "1  Four"). A fifth group is refused ("Add group" is disabled at four).
- [ ] Group cues: with two groups holding cues, launch one cue in each: both show "Playing", and launching another cue in one group replaces only that group's cue. The header reads "Now Drums 1 · Stab 2" (group name and number) and, while a cue waits, "Next <group> <n>" with four beat dots counting down.
- [ ] Section picks: in the editor, open a section and set its pick dropdown for a group to a cue (the dropdown reads "keep" when it leaves the group alone). On Perform the section's pad shows a coloured dot and number for each pick; hover the pad: those cues outline in their rows. Launch the section: its own targets and the picked cues start together on the section's clock, the picked cues show "Playing" in their rows, and the section header reads "Now <section> · <group> <n>". Double-click: everything jumps.
- [ ] Section limit and conflicts: the editor refuses a pick that would take a section past 16 sequencers or 16 macros, and shows a "Conflict:" line when two groups set the same sequencer or macro.
- [ ] Delete a group in the editor: its cues become sections on Perform; Ctrl+Z restores the group and its cues in one step.
- [ ] KeyLab Essential mk3 pads (Kosta only: needs the controller, factory pad notes, channel 10): with part groups, bank A pads 1-8 launch sections 1-8; bank B with one or two groups launches group 1's cues 1-4 from the top row and group 2's from the bottom row; with three or four groups each column is a group, cue 1 on the top pad and cue 2 below. Tap launches, a second tap of the same pad within 0.3 s jumps. In a patch without groups bank A launches cues 1-8 and bank B plays notes.
- [ ] Pads menu (Kosta only for the pad effect): on Perform, open "Pads" in the top bar; for bank A and bank B choose "Cues" or "Notes". With Notes the pads play the patch's notes and do not launch; with Cues they launch. Ctrl+Z undoes the change; save and reopen: the choice is kept.
- [ ] Mapping view: on Perform press "KeyLab · show mapping" (it shows a check mark): yellow badges appear on the controls a hardware control drives, for example E1 to E8 on the macros (with a KeyLab Essential mk3 as MIDI input), A1 to A8 and B1 to B8 on the cue pads, and a learned CC or note as "CC n" or "Note n". Press it again: the page is clean. Quit and relaunch: it is off; it is not saved in the patch.
- [ ] Lesson 8 "kabl in a DAW", standalone path: only one step shows, "Take your sound to a DAW": Save As, and the step ticks.
- [ ] Lesson 8, plugin path (Kosta only: needs a DAW; REAPER): play a MIDI clip on kabl's track (step ticks when the host plays); tick "Host clock (off = Free)" at the top of the plugin window (the drums follow the host tempo and transport); open "Automation slots" and set Slot 1 to the Macros module's m1; arm the lane for Latch in REAPER, play and turn the macro; set the lane to Read and play: the host moves the macro.
- [ ] Leave a lesson by opening another sound: the panel says "Another sound was opened" and offers "Open the lesson patch again".

## 10. Composites and faces
- [ ] Sounds, Composites filter: lists the factory composites (Space, Drum Kit, Sequenced Part, Sequenced Part Sub, Glue Bus, Analog Voice, Tone Stage, Amp Env, Dual Osc, Stereo Sum). Select one: the detail shows "Insert" with its newest version (v2 for Dual Osc and Stereo Sum, v1 for the others), Rename and Delete.
- [ ] Press "Insert v1" on Tone Stage: the rack opens with an instance on it and a message "Inserted ... as instance #N". Its face shows its controls (for example Drive, Tone, Trim); turn one while a source plays: the sound changes.
- [ ] Open Lichen, Laundromat, Balcony, Corner Store and Willow (factory presets migrated to composites). Each rack is made of a few composite blocks, and each plays as before.
- [ ] Analog Voice: the face knob for the filter envelope depth is "Env Depth" (renamed from "Env Amt"); an upward drag raises the envelope's effect on the filter, audibly.
- [ ] Glue Bus on a groove: play a groove through it with the kick patched to Duck In: the music dips on each kick, and the duck compressor display (set by the Duck knob, default -20 dB) shows gain reduction on each hit. With nothing on Duck In the dips stop and only the Threshold compressor works.
- [ ] A composite face control that maps to several parameters (for example a macro-like knob) moves them together with their own scales, with no clipping at the ends.
- [ ] Fold the face with the expand chip: the face goes to a compact width and expands back; the controls keep their values.
- [ ] Right-click a composite, Pin to Perform: its controls appear as cards on Perform and turning one changes the sound.
- [ ] Right-click a composite and choose "Edit face..." (or "Edit face" on its face), open the design page, press Capture under Snapshots, change controls, press Recall: they return to the captured values (a morph over the snapshot's beats if set).
- [ ] Rename a composite in Sounds, then Delete it: Delete asks "Delete composite?" first; Cancel keeps it.
- [ ] With a plugin instance (Kosta only, DAW): Insert a composite, save the project, reopen: the instance and its values return.

## 11. MIDI knob maps (Kosta only: needs a MIDI controller)
- [ ] Plug in a controller from the built-in list (Arturia KeyLab and MiniLab, Novation Launchkey and Launch Control XL, Akai MPK and MPD, Native Instruments Komplete Kontrol A and Kontrol S mk3, M-Audio Oxygen Pro and Keystation Pro 88, Korg nanoKONTROL2, Nektar Impact LX mk3, Alesis V49 mkII and VI, Roland A-300PRO) and put it in the mode the map names.
- [ ] Open the gear menu: "Macro knobs" shows the controller name and its mode, and the grid M1 to M8 shows "CC n · any ch" for each knob. Turn knob 1: macro m1 moves; knob 2 moves m2.
- [ ] Press "Set up macro knobs" and turn knobs 1 to 8 (or Skip one): the grid shows your own CCs and "Forget" appears; Forget returns to the built-in map.
- [ ] A controller not on the list: the section says "No profile: macros follow only the patch's own MIDI mappings."

## 12. Linux install
- [ ] Extract the release tarball and run `./install.sh`: it installs `~/.local/bin/kabl-ui`, the factory sounds and composites under `~/.local/share/kabl`, the desktop entry and icons, and `~/.clap/kabl.clap`. The launcher shows the kabl entry with a readable icon, and the window icon is readable too.
- [ ] Launch from the launcher: the sounds load and the Start card appears on a clean config.
- [ ] `./install.sh --uninstall` removes those files and says your sounds are untouched; if you had saved any sounds, `~/.local/share/kabl/sounds` is still there.

## 13. Windows (Kosta only: real Windows machine)
- [ ] Run `kabl-<version>-windows-x64-setup.exe` (not code-signed: SmartScreen warns). It shows the GPL licence, then installs to `C:\Program Files\kabl`, `%CommonProgramFiles%\VST3\kabl.vst3`, `%CommonProgramFiles%\CLAP\kabl.clap`, and adds a Start menu entry "kabl" with the kabl icon.
- [ ] Start menu, kabl: the standalone opens with no console window, the Start card appears, Pluck line plays through the chosen output, and the window follows DPI scaling and resizes.
- [ ] A VST3 host (REAPER) finds `kabl.vst3`: load it on a track, MIDI notes sound, parameters appear and can be automated, the editor opens and closes repeatedly without a crash, and keys not used by kabl reach the host.
- [ ] Project save and reopen in the host restore the patch.
- [ ] The portable zip holds the same files as the install.
- [ ] Uninstall removes the program files; `Documents\kabl`, `%APPDATA%\kabl` and `%LOCALAPPDATA%\kabl` remain.
- [ ] ASIO (needs an ASIO driver): in the installed standalone, the output dropdown lists `ASIO: <driver>` after the Windows outputs, and Windows audio stays the default. Pick it: sound plays without crackle; quit and relaunch: it is reopened.
- [ ] Microsoft Store package (needs a Store or signed build of `kabl-<version>-x64.msix`): it installs and starts; the first launch shows "Plugins are a separate download" once, and the settings menu has "Install plugins...", which opens the plugin page. A sound saved there also shows in the plugin from the installer, and is still in `Documents\kabl` after uninstalling the app.

## 14. Language, tempo and parts
- [ ] Language choice: while English is the only translated language, the settings menu has no Language row. With a build where another language is at least 95% translated, the row lists it; pick it: the translated texts change at once, and the choice is kept after relaunch.
- [ ] Tempo sync: add a Tempo module, patch its bpm to a Delay's bpm input and its beat to an LFO's beat input, with sync on both set to a division, not Free. Change the Clock's tempo: the echoes and the LFO follow. In a DAW, in a patch with no Clock, tick "Host clock": they follow the host's tempo.
- [ ] Tempo presets: in the standalone (120 bpm), hold a chord on Pump House: it ducks on every beat. On Afterglow raise the Chop knob and hold a note: it is gated in time. Save both with "Save As...", open them from Your Sounds in the plugin in a DAW, tick "Host clock", play the transport and change the DAW's tempo: the ducking and the chopping follow.
- [ ] Add as part: in Sounds, select Afterglow and press "Add as part" in an open patch: one card appears with the sound's pinned controls and named macros as knobs and a "Keys" tag, and the keys play it. Turn a knob, then double-click it: the part follows the sound again.
- [ ] Changed and Make local: add one of your own saved sounds as a part and save the patch; change that sound, save it, and reopen the patch: the part shows "Changed". Its menu offers "Use this version" (the mark goes away) and "Make local" (the part now follows a copy under Your Sounds).
- [ ] Full / Dry: on a factory sound's part the switch is greyed and shows Full. Save the patch and reopen it: the parts and their knob values return.

## Verdict
- [ ] Accept 1.0, or list blockers: ____________________
