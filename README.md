<p align="center"><img src="packaging/linux/logo/kabl-lockup.svg" alt="kabl" width="320"></p>

# kabl

A legible modular synthesizer, written in Rust. Cables are instruments, patches explain
themselves, and the sound you hear can be traced back through the patch.

kabl 1.0 is for **Linux** and **Windows** (x64). It runs as:

- a **standalone synthesizer** (`kabl-ui`: a rack, a Perform view and a Sounds browser), on
  both;
- a **CLAP instrument plugin** (`kabl.clap`), on both; on Linux it is tested in REAPER and with
  the CLAP validator;
- a **VST3 instrument plugin** (`kabl.vst3`), on Windows.

On Windows, CI builds and tests the app, runs the VST3 validator and a test host, and installs
the package; a real DAW, real audio devices and ASIO drivers are not covered by it.

<p align="center"><img src="docs/readme-v1/rack-dark-1280x800.webp" alt="The kabl rack: a sequenced acid bass, its cables listed in the Routing panel" width="800"></p>

<p align="center"><img src="docs/readme-v1/perform-dark-1280x800.webp" alt="An example Perform view, with part groups added in the cues editor (not how Acid Line ships): transport and sequences on the left, macros and the Cues card with Sections, Drums and Stab rows on the right" width="800"></p>

<p align="center"><img src="docs/readme-v1/sounds-dark-1280x800.webp" alt="The Sounds browser with a sound previewing" width="800"></p>

## What is in it

- **Modules (over 50 built-in kinds):** analog-style, FM (two- and six-operator) and wavetable
  oscillators; state-variable, ladder, comb and formant filters, a vocoder; ADSR, LFO, noise,
  random, sample and hold, slew; clock, a read-only tempo module, clock divider, step sequencer, arpeggiator, quantizer,
  logic and comparator; kick, snare, clap, hat and tom voices and a drum grid; VCA, gain, mixer,
  pan, crossfade, ring modulator; drive, bitcrusher, chorus, phaser, flanger, delay, reverb, EQ,
  compressor, limiter; macros, cues, MIDI and audio in, output.
- **Composites and faces:** wrap modules into a composite of your own, choose the controls on
  its face, and publish it to reuse in other patches. A set of factory composites (a voice, a
  drum kit, a sequenced part, a bus compressor and more) is in the Sounds browser, in the app and
  the plugins.
- **Sounds as parts:** "Add as part" in the Sounds browser puts a sound into the open patch as
  a part that follows the library sound, with its pinned controls and named macros as knobs.
  The keyboard plays the selected part. A part is marked when its sound has changed, can be
  made local, and has a Full / Dry switch for sounds that mark their own effects section (no
  factory sound does yet). Sequenced sounds and sounds that use code or tables cannot be parts.
- **Learning:** lessons in the Learn tab, each in its own patch, with a Start card on the first
  run, and short recipes.
- **Code modules:** add your own module kinds, written in Rust (or C) with the creator SDK in
  [`sdk/`](sdk/README.md) and built with `cargo kabl`. A module is a `.kablmod` file: drop it on
  the kabl window to install it. Code runs as sandboxed WebAssembly with a CPU budget; a module
  that fails or overruns fades out alone while the rest of the synth keeps playing. A song that
  uses a code module carries its code, so it opens anywhere. The SDK is a preview: its interface
  may still change.
- **Functional cables:** a cable can carry a step pattern, a pass probability, an A/B morph
  and glide, all locked to the patch clock, and macros can drive cable parameters.
- **Perform:** a page for playing a piece. Transport and Sequences are on the left; the Macros
  card and the Cues card are on the right. A cue pad launches on the next bar and morphs the
  macros to its values; double-click jumps. A patch can keep one flat row of cues (Sections), or
  add up to four part groups (lanes of cues that replace each other) with sections that pick one
  cue per group. In the standalone app, an Arturia KeyLab Essential mk3 launches the cues from
  its pad banks A and B (the "Pads" menu switches a bank to notes), and "KeyLab · show mapping" labels each control a
  hardware control drives. The picture above is an example: Acid Line with part groups added
  in the cues editor, not how that sound ships.
- **Factory bank:** over 100 sounds in the app and the plugins, from `patches/` (installed as
  `share/kabl/patches`): bass, lead, keys, pad, pluck and groove sounds, vocoder and chopped-voice sounds (Sock Puppet and
  Automaton have a built-in formant mouth and also take your own voice on `audio.in`), FX
  sounds (bowls, drones, risers, impacts), each played from a few named macros, and self-playing pieces
  with cues. The Sounds browser searches them and previews any sound at matched
  loudness before you load it. Your own sounds are saved to
  `~/.local/share/kabl/sounds` (Windows: `Documents\kabl\sounds`) and are never touched by an
  upgrade or an uninstall.
- **Real-time safe audio path:** no allocation or locking in the callback; the tests enforce it
  (`assert_no_alloc`).

## Install (Linux, from the tarball)

Download `kabl-<version>-linux-<arch>.tar.gz` from the Releases page, then:

```
tar -xzf kabl-*-linux-*.tar.gz
cd kabl-*-linux-*
./install.sh            # standalone + desktop entry + icons under ~/.local, plugin as ~/.clap/kabl.clap
./install.sh --uninstall
```

`./install.sh --prefix DIR --clap-dir DIR2` installs elsewhere. The plugin finds the factory
sounds and composites only under `~/.local`, `/usr/local` or `/usr`; with another `--prefix`,
set `KABL_FACTORY_DIR` and `KABL_FACTORY_COMPOSITES_DIR` for your host. You can also run
`bin/kabl-ui` straight from the extracted folder without installing. Needs ALSA (`libasound2`), X11 or
Wayland with OpenGL, and `libxkbcommon-x11`.

## Install (Windows)

Download `kabl-<version>-windows-x64-setup.exe` from the Releases page and run it. It is not
code-signed, so SmartScreen may warn. It needs admin rights and installs:

- the standalone, with its factory sounds and composites, to `C:\Program Files\kabl`, with a
  Start menu entry **kabl**;
- `kabl.vst3` to `C:\Program Files\Common Files\VST3`;
- `kabl.clap` to `C:\Program Files\Common Files\CLAP`.

The plugins use the factory sounds and composites installed in `C:\Program Files\kabl`.

Uninstall from Settings > Apps; your sounds in `Documents\kabl` stay.

Without installing, extract `kabl-<version>-windows-x64.zip` and run `kabl-ui.exe`. For the
plugins, copy `VST3\kabl.vst3` (the whole folder) and `CLAP\kabl.clap` to the two folders
above, then rescan plugins in your host. For the plugins to find the factory sounds and
composites, also copy `share\kabl` to `C:\Program Files\kabl\share\kabl`, or set
`KABL_FACTORY_DIR` and `KABL_FACTORY_COMPOSITES_DIR`.

The repository also builds a Microsoft Store package (MSIX) of the standalone app alone; the
plugins come from the installer. Details: [`packaging/windows/README.md`](packaging/windows/README.md).

## Run

```
kabl-ui                    # opens the sound browser
kabl-ui --size 1280x800    # smaller window
```

In a DAW, scan your plugin folders (Linux: `~/.clap` or the folder you chose; Windows: the VST3
or CLAP folder above) and load **kabl** as an instrument.
Logs are written to `~/.local/state/kabl/logs/kabl.log` (Windows:
`%LOCALAPPDATA%\kabl\logs\kabl.log`); the full list of options and environment overrides is in
the package's `README.txt` and
[`docs/find-play-save/README.md`](docs/find-play-save/README.md).

## Build from source

Needs a current stable Rust toolchain and, on Debian or Ubuntu,
`libasound2-dev libxkbcommon-dev libdbus-1-dev`.

```
cargo run --release -p kabl-ui          # run from the checkout
cargo build --release -p kabl-clap      # target/release/libkabl_clap.so, the plugin
packaging/linux/package.sh              # the release tarball, in target/dist
cargo install --path crates/cargo-kabl  # `cargo kabl`, to build code modules (see sdk/SDK.md)
cargo test --workspace
cargo fmt --all -- --check
```

`crates/`: `core` (op log, patch state, file format, no audio dependencies), `engine` (graph
compiler, scheduler, voices), `modules` (built-in kinds and the code-module host), `cables`,
`ui` (egui rack and sound browser), `standalone` (app support for `kabl-ui`, and the `kabl`
CLI: `.kabl` file tools and a test render; it plays no audio, live play is `kabl-ui`), `clap` (plugin), `cargo-kabl` (the module build tool). `sdk/` is
the creator SDK (0BSD), a separate workspace. `vendor/nice-plug` is a vendored copy of the plugin
framework (ISC), see `vendor/nice-plug/STRICT-PROFILE.md`.

## Translations

kabl is translated on [Hosted Weblate](https://hosted.weblate.org/projects/kabl/), which hosts
libre projects for free. Anyone can help translate it there, no Git needed. So far only a few
texts can be translated; the rest of the interface is English. How the catalogs work:
[`docs/TRANSLATING.md`](docs/TRANSLATING.md).

## Documentation

- [`CHANGELOG.md`](CHANGELOG.md): what each release contains.
- [`docs/ROADMAP.md`](docs/ROADMAP.md): the plan; [`docs/STATE.md`](docs/STATE.md): the latest working state.
- [`docs/PRODUCT-PLAN.md`](docs/PRODUCT-PLAN.md): intent and delivery order.
- [`docs/decisions.md`](docs/decisions.md): every non-trivial choice and the alternative rejected.
- [`docs/functional-cables/README.md`](docs/functional-cables/README.md), [`docs/find-play-save/README.md`](docs/find-play-save/README.md): feature guides.
- [`sdk/SDK.md`](sdk/SDK.md): writing, building, testing and sharing a code module.
- [`docs/benchmarks.md`](docs/benchmarks.md), [`docs/eng-v1/REAPER-CODE-BENCH.md`](docs/eng-v1/REAPER-CODE-BENCH.md): measured performance.

## Licence

Source code: GPL-3.0-or-later ([`LICENSE`](LICENSE), owner and additional terms in
[`COPYRIGHT`](COPYRIGHT)). The name "kabl" and the logo are reserved
([`TRADEMARKS.md`](TRADEMARKS.md)); a fork needs its own name and says "Based on kabl". Music you
make with kabl is yours, with no conditions. Dependency licences:
[`THIRD-PARTY-NOTICES.md`](THIRD-PARTY-NOTICES.md). Fonts, wavetables, logo, patches and docs:
[`ASSET-LICENSES.md`](ASSET-LICENSES.md). Contributing: [`CONTRIBUTING.md`](CONTRIBUTING.md). Audit:
[`docs/licensing/AUDIT.md`](docs/licensing/AUDIT.md).

ASIO (Windows): the Windows build of `kabl-ui` plays through ASIO drivers. It is built with the
Steinberg ASIO SDK 2.3.4 (2025-10-15), which kabl uses under the GNU GPL version 3 only, so that
Windows build is distributed under GPL-3.0-only. kabl's own source stays GPL-3.0-or-later, and the
plugins and the Linux build do not contain the SDK. ASIO SDK (c) 2025, Steinberg Media
Technologies GmbH. ASIO is a registered trademark of Steinberg Media Technologies GmbH.
Corresponding Source for the SDK: <https://download.steinberg.net/sdk_downloads/ASIO-SDK_2.3.4_2025-10-15.zip> (SHA-256 `d5ebf0c20dd2c5f43771fd0c1418f4b361bf52434ee670097cfa6b3a335e2eca`). To build
it: `cargo build --release -p kabl-ui --features asio` on Windows with LLVM installed and
`CPAL_ASIO_DIR` set to the unpacked `ASIOSDK` folder.
