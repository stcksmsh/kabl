# ui-help: kabl-ui prints its options instead of opening

## Task
`kabl-ui` ignores options it does not know. `kabl-ui --help` therefore opens the app, takes the audio output and plays. That has happened to agents and will happen to users. `--help` prints the options, and an unknown option prints one line of error and the options, both before anything is opened.

## Branch
claude/ui-help, from origin/claude/av-main

## Requires
nothing

## Scope
In: crates/ui/src/app/startup.rs, crates/ui/src/app/tests.rs
Out: `crates/ui/src/app/{av,audio,session,frame,midi,timing,callback}.rs`; `crates/standalone/**` (its log option is read there; do not change it); what the existing options do; `docs/**`.

## Facts
Read on 2026-12-23 at 0db00da1.
- `run()` in `crates/ui/src/app/startup.rs` reads the arguments by looking for a name: `--patch`, `--size`, `--midi`, `--rate`, `--frames`, `--record-dir` take a value; `--browser`, `--no-rt`, `--input`, `--perform` do not. The log level is read by `kabl_standalone::applog::level_from` (`--log-level`). Look for others in `main.rs` and `app/` before you write the list.
- The log is opened first, then settings and the library.
- A desktop's file manager may pass a file without an option: look at how the app is launched (`.desktop` file, installers) and keep whatever is passed today working.

## Constraints
- No new dependency. Each option in one line, plain words. Options that take a value and get none keep today's behaviour.
- `--help` and `-h`: to standard output, exit code 0. Unknown option: to standard error, exit code 2. Neither writes a log file, reads settings, or opens audio, MIDI or a window.
- Environment variables for measurements are not listed.

## Edges
- A value that looks like an option (`--patch --help`): `--help` wins.
- An argument without a dash, and macOS's `-psn_...`: as today.
- Every option that scripts in this repository use (`tools/`, `.github/`, `docs/`) is still accepted: search for them.

## Deliverables
PR to `claude/av-main` with the printed text in its body.

## Done means
1. `--help` and `-h` print every option the app reads: a test fails if an option read in `startup.rs` or by the log is missing from the text, best by reading both from one list.
2. An unknown option is refused before anything opens: a test on the parsing function fails if `--hepl` is accepted or a known option refused.
3. The built program run as `kabl-ui --help` and `kabl-ui --hepl` ends at once with code 0 and 2, without a log file and without an audio stream.
4. Nothing else moved: `cargo test -p kabl-ui` passes, clippy with `-D warnings` is clean.
