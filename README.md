<p align="center"><img src="packaging/linux/logo/kabl-lockup.svg" alt="kabl" width="320"></p>

# kabl

A legible modular synthesizer, written in Rust. Cables are instruments, patches explain
themselves, and the sound you hear can be traced back through the patch.

kabl runs as a **standalone synthesizer** (`kabl-ui`: a rack, a Perform view and a Sounds
browser) and as a **CLAP instrument plugin** (`kabl.clap`, tested in REAPER and with the CLAP
validator). Linux is the supported platform for 1.0.

<p align="center"><img src="docs/readme-v1/rack-dark-1280x800.webp" alt="The kabl rack: a sequenced acid bass, its cables listed in the Routing panel" width="800"></p>

<p align="center"><img src="docs/readme-v1/perform-dark-1280x800.webp" alt="An example Perform view, with part groups added in the cues editor (not how Acid Line ships): transport and sequences on the left, macros and the Cues card with Sections, Drums and Stab rows on the right" width="800"></p>

<p align="center"><img src="docs/readme-v1/sounds-dark-1280x800.webp" alt="The Sounds browser with a sound previewing" width="800"></p>

## What is in it

- **Modules (53 built-in kinds):** analog-style, FM (two- and six-operator) and wavetable
  oscillators; state-variable, ladder, comb and formant filters, a vocoder; ADSR, LFO, noise,
  random, sample and hold, slew; clock, clock divider, step sequencer, arpeggiator, quantizer,
  logic and comparator; kick, snare, clap, hat and tom voices and a drum grid; VCA, gain, mixer,
  pan, crossfade, ring modulator; drive, bitcrusher, chorus, phaser, flanger, delay, reverb, EQ,
  compressor, limiter; macros, cues, MIDI and audio in, output. Composite modules can be built
  from these and saved.
- **Code modules:** add your own module kinds, written in Rust (or C) with the creator SDK in
  [`sdk/`](sdk/README.md) and built with `cargo kabl`. A module is a `.kablmod` file: drop it on
  the kabl window to install it. Code runs as sandboxed WebAssembly with a CPU budget; a module
  that fails or overruns fades out alone while the rest of the synth keeps playing. A song that
  uses a code module carries its code, so it opens anywhere. The SDK is a preview: its interface
  may change before 1.0.
- **Functional cables:** a cable can carry a step pattern, a pass probability, an A/B morph
  and glide, all locked to the patch clock, and macros can drive cable parameters.
- **Perform:** a page for playing a piece. Transport and Sequences are on the left; the Macros
  card and the Cues card are on the right. A cue pad launches on the next bar and morphs the
  macros to its values; double-click jumps. A patch can keep one flat row of cues (Sections), or
  add up to four part groups (lanes of cues that replace each other) with sections that pick one
  cue per group. An Arturia KeyLab Essential mk3 launches the cues from its pad banks A and B
  (the "Pads" menu switches a bank to notes), and "KeyLab · show mapping" labels each control a
  hardware control drives. The picture above is an example: Acid Line with part groups added
  in the cues editor, not how that sound ships.
- **Factory bank:** over 100 sounds in `patches/` (installed as `share/kabl/patches`): bass,
  lead, keys, pad, pluck and groove sounds, vocoder and chopped-voice sounds (Sock Puppet and
  Automaton have a built-in formant mouth and also take your own voice on `audio.in`), FX
  sounds (bowls, drones, risers, impacts), each played from a few named macros, and self-playing pieces
  with cues. The Sounds browser searches them and previews any sound at matched
  loudness before you load it, in the app and in the plugin. Your own sounds are saved to
  `~/.local/share/kabl/sounds` and are never touched by an upgrade or an uninstall.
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

`./install.sh --prefix DIR --clap-dir DIR2` installs elsewhere. You can also run `bin/kabl-ui`
straight from the extracted folder without installing. Needs ALSA (`libasound2`), X11 or
Wayland with OpenGL, and `libxkbcommon-x11`.

## Run

```
kabl-ui                    # opens the sound browser
kabl-ui --size 1280x800    # smaller window
```

In a DAW, scan `~/.clap` (or the folder you chose) and load **kabl** as an instrument.
Logs are written to `~/.local/state/kabl/logs/kabl.log`; the full list of options and
environment overrides is in the tarball's `README.txt` and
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

## Documentation

- [`docs/STATUS.md`](docs/STATUS.md): current state and what is next.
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
