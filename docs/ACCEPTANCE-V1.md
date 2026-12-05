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
- [ ] Perform view: switch to it, turn a macro, trigger a scene or cue. Sound changes smoothly, no clicks.
- [ ] Sounds browser: search a word (for example "pluck"), click a result. Preview is audible at once; leaving the browser stops it with no stuck note.
- [ ] Load a sound, change a knob, Save As a new name. Reopen it from Sounds: the change is there and the factory file is unchanged.
- [ ] Save, quit, relaunch, open. The patch restores exactly (knobs, cables, scene).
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
- [ ] Perform view uses the teal accent; each track's lane has its own colour; the teal accent is on the macro arcs, play button and scenes.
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

## 9. Learn tab: lessons 00 to 6 and 8
Open the Learn tab in the drawer ("Lessons"); each lesson opens in its own patch and your patch is kept. A step ticks itself when you do what it asks; Next skips a step.
- [ ] Lesson 00 "Start here" (the Start card on first run): Hear it, Turn this knob (Cutoff), Try a macro (Brightness or Space), Find more sounds (open Sounds). Each step ticks when done.
- [ ] Lesson 1 "Find and play sounds": preview with the row play button in Sounds (nothing in the patch changes), open Glass Elevator from the Keys shelf with Open, play notes (keys A to K), star it, turn Tine, Ring, Tremolo or Space on Perform, then Save As "My first variation". It appears under Your Sounds.
- [ ] Lesson 2 "Change sounds": press ? on the Sustain card on Perform (Explain names ADSR #6); turn the pluck into a pad; right-click Filter #3, Pin to Perform, Cutoff: a Cutoff card appears on Perform; Save As.
- [ ] Lesson 3 "Signal flow": inspect the VA Oscillator out then the VCA out (the inspector shows buzzy then darker); drag the cable from the VCA to the Output off and play: silence; press Why no sound? (it points at the break); Ctrl+Z restores the cable and the sound.
- [ ] Lesson 6 "Perform" (Cue Macros): open Perform, press Run on the clock card, turn Brightness, Space or Width; press Chorus on the Scenes card (macros glide over eight beats); set macros and use the Scenes card's menu "Store macros into Chorus"; launch Verse then Chorus (it morphs to your values). Standalone: press Record, launch a scene, press Stop; a WAV is written to the folder shown next to Record.
- [ ] Lesson 6, Learn on a macro card with a MIDI controller (Kosta only: needs a controller): turn a knob; the macro follows it and its chip shows the CC number. Without a controller, Next skips the step.
- [ ] Lesson 8 "kabl in a DAW", standalone path: only one step shows, "Take your sound to a DAW": Save As, and the step ticks.
- [ ] Lesson 8, plugin path (Kosta only: needs a DAW; REAPER): play a MIDI clip on kabl's track (step ticks when the host plays); tick "Host clock (off = Free)" at the top of the plugin window (the drums follow the host tempo and transport); open "Automation slots" and set Slot 1 to macro #1 m1; arm the lane for Latch in REAPER, play and turn the macro; set the lane to Read and play: the host moves the macro.
- [ ] Leave a lesson by opening another sound: the panel says "Another sound was opened" and offers "Open the lesson patch again".

## 10. Composites and faces
- [ ] Sounds, Composites filter: lists the factory composites (Space, Drum Kit, Sequenced Part, Sequenced Part Sub, Glue Bus, Analog Voice, Tone Stage, Amp Env, Dual Osc, Stereo Sum). Select one: the detail shows "Insert v1", Rename and Delete.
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
- [ ] Uninstall removes the program files; `%APPDATA%\kabl` and `%LOCALAPPDATA%\kabl` remain.

## Verdict
- [ ] Accept 1.0, or list blockers: ____________________
