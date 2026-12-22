# Changelog

## 1.0.0

First stable release of kabl: a modular synthesizer for Linux and Windows. It runs as the
standalone `kabl-ui` app and as a CLAP plugin on both, and as a VST3 plugin on Windows.

### Engine and modules
- Real-time-safe engine with engine-wide flush-to-zero, a compile pipeline split into stages, and
  no audio-path panics.
- Oscillators, FM voice, filters, envelopes, sequencers (32 steps per pattern, with pages), drums,
  vocoder, delay, reverb, compressor, limiter, mixer, macros, cues, MIDI and audio in.
- Composite modules, functional cables (step patterns, pass probability, A/B morph, glide, all
  locked to the patch clock) and macros that drive cable parameters.
- A read-only `tempo` module (the host in a plugin with Host clock on, else the patch
  clock, else 120 bpm), tempo inputs on the LFO and the delay, and a tempo-synced PUMP shape on
  the LFO.
- The vocoder is intelligible on a real voice.
- The VA oscillator's triangle is band-limited (polyBLAMP), so it aliases much less at high notes, also
  with hard sync. Patches that use the triangle sound slightly cleaner.

### Composites and faces
- Wrap modules into a composite, choose the controls on its face (one control can move several
  parameters, each on its own scale), take snapshots, and publish versions to your library.
- Factory composites in the app and the plugins, found and inserted from the Sounds browser.

### Sounds as parts
- "Add as part" puts a sound into a patch as a reference that follows the library sound. Its card
  shows the sound's pinned controls and named macros; the keyboard plays the selected part.
- A part is marked "Changed" when its sound has changed, and can be made local. A Full / Dry
  switch leaves out a sound's own effects where the sound marks them; no factory sound does yet.

### Code modules and the creator SDK
- Write your own modules in Rust (or C) with `kabl-module-sdk` and `cargo kabl` (new, build,
  validate, test, pack).
- Modules ship as `.kablmod` files; drop one on the window to install it.
- Code runs as sandboxed WebAssembly. A fuel budget is measured against the real sample rate, shared
  per module and in total; a module that fails or overruns fades out alone instead of crashing the
  synth. Songs embed the code they use, so they open anywhere.
- A code module that declares more ports than the engine supports (4 inputs, 8 outputs, a stereo port
  counting as 2) is refused when it is registered, with a clear error instead of a confusing failure
  at compile time.

### Living-rack UI (look B)
- Rack faces with live displays (filter curves, mixer peak meters, delay flash, travelling gate
  light) and cables that glow from the live signal.
- Knob feel: hover value, focus ring, double-click reset, arrow keys. Transitions for the drawer,
  views and toasts; reduced-motion and system-theme support.
- Cue, pattern and wavetable editors, cable route drawer, file browser and compare panel.
- Switchable cable palettes.

### Lessons
- Lessons in the Learn tab, from the first sound to building a voice, reusable modules and kabl
  in a DAW, plus short recipes. The first run opens a patch that already plays, with lesson 00
  on a Start card.

### Perform and Sounds
- Perform view in look B with a teal accent.
- In Perform, only the cue you launched shows Playing (or Queued while it waits for the bar).
- Cues: a click morphs the macros on the next bar, a double-click jumps. Up to four part groups,
  with sections that pick one cue per group.
- In the standalone app, KeyLab Essential mk3 pads launch cues, and common controllers have
  built-in macro knob maps.
- Sounds browser with search and an audible preview at matched loudness, in the app and the
  plugins.
- Patches are single `.kabl` files; your own sounds live in `~/.local/share/kabl/sounds` and are
  never touched by an upgrade.

### Factory bank
- In the app and the plugins, more than 100 factory sounds: bass, lead, keys, pad, pluck and groove sounds;
  vocoder and voice sounds; FX (bowls, drones, risers, impacts); and Piece presets,
  self-playing pieces with cues. Each sound is played from a few named macros, checked for clicks, limiter pinning and
  NaN.

### Plugins
- CLAP, and on Windows VST3, with host automation slots and an optional host clock.

### Translations
- A first set of texts can be translated on Hosted Weblate. A language appears in the settings
  menu once about 95% of them are translated; the rest of the interface is English.

### Accessibility
- Screen-reader support through AccessKit in the standalone, deliberate text options, focus rings,
  and keyboard control of knobs.

### Packaging
- Linux tarball with installer script (`install.sh`), desktop entry and icons, third-party notices.
- Windows installer and portable zip with the standalone app (and its factory sounds and
  composites), VST3 and CLAP. The installed plugins use the same factory content. They are not
  code-signed.
- The Windows standalone can play through ASIO drivers; that `kabl-ui.exe` is GPL-3.0-only.
- Microsoft Store build of the standalone app (feature `store`): a one-time note on first launch and
  an "Install plugins..." item in the settings menu link to the kabl website for the VST3 and CLAP
  plugins.
- Microsoft Store package (MSIX) of the standalone app. It keeps your sounds, library and settings
  in `Documents\kabl`, shared with the VST3 and CLAP plugins and kept on uninstall.
- Windows: your sounds, library and settings now live in `Documents\kabl`, shared by the app and
  the plugins whichever way they were installed. The old `%APPDATA%\kabl` folder is copied there once
  and kept as it was.

### Notes
- The saved-sound format is schema 12. Schema 8 and later open; older schemas are not migrated.
- The code-module ABI is versioned on its own (ABI v0, preview rules) and the SDK crate keeps its own
  version (0.1.0).
