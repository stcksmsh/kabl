#!/usr/bin/env bash
# Builds a relocatable Linux package of kabl (docs/find-play-save/README.md, "Install"):
#
#   kabl-<version>-linux-<arch>/
#     bin/kabl-ui                          standalone
#     lib/clap/kabl.clap                   CLAP plugin
#     share/kabl/patches/...               factory sounds as .kabl files, packed from patches/
#                                          (found relative to bin/)
#     share/kabl/factory-composites/...    factory composites (<name>/vN.json), copied from
#                                          composites/; not share/kabl/composites, which under
#                                          ~/.local is the user's composite library
#     share/applications/kabl.desktop, share/icons/hicolor/...
#     install.sh                           installs (and --uninstall removes) under ~/.local and ~/.clap
#     LICENSE, COPYRIGHT, TRADEMARKS.md, THIRD-PARTY-NOTICES.md, ASSET-LICENSES.md, README.txt
#
# and kabl-<version>-linux-<arch>.tar.gz next to it, in $OUT (default target/dist).
# Extract anywhere and run bin/kabl-ui, or run ./install.sh. Nothing is read from the source
# checkout at run time.
set -euo pipefail
cd "$(dirname "$0")/../.."
# KABL_VERSION overrides the name only (release candidates: 1.0.0-rc.1); Cargo.toml stays X.Y.Z.
VERSION=${KABL_VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)}
NAME="kabl-$VERSION-linux-$(uname -m)"
OUT=${OUT:-target/dist}
# Two invocations: with one, --bin applies to every -p and silently drops the plugin's cdylib.
cargo build --release -p kabl-ui --bin kabl-ui
cargo build --release -p kabl-clap
# The app reads only .kabl files; the factory sounds are folders in git. Pack them with the
# same code as `kabl pack`.
cargo build --release -p kabl-standalone --bin kabl
rm -rf "$OUT/$NAME" "$OUT/$NAME.tar.gz"
mkdir -p "$OUT/$NAME/bin" "$OUT/$NAME/lib/clap" "$OUT/$NAME/share/kabl" "$OUT/$NAME/share/applications"
cp target/release/kabl-ui "$OUT/$NAME/bin/"
cp target/release/libkabl_clap.so "$OUT/$NAME/lib/clap/kabl.clap"
cp packaging/linux/kabl.desktop "$OUT/$NAME/share/applications/"
mkdir "$OUT/$NAME/share/icons"
cp -r packaging/linux/logo/hicolor "$OUT/$NAME/share/icons/hicolor"
cp packaging/linux/install.sh "$OUT/$NAME/"
cp LICENSE COPYRIGHT TRADEMARKS.md THIRD-PARTY-NOTICES.md ASSET-LICENSES.md "$OUT/$NAME/"
target/release/kabl pack-tree patches "$OUT/$NAME/share/kabl/patches"
# Factory composites are already single JSON files: copied as they are.
cp -r composites "$OUT/$NAME/share/kabl/factory-composites"
cat > "$OUT/$NAME/README.txt" <<TXT
kabl $VERSION (Linux, $(uname -m)), built from $(git rev-parse --short HEAD 2>/dev/null || echo unknown).
License: GPL-3.0-or-later (LICENSE; owner and notice: COPYRIGHT; name and logo: TRADEMARKS.md;
third parties and assets: THIRD-PARTY-NOTICES.md, ASSET-LICENSES.md).
Source code for this exact build: https://github.com/stcksmsh/kabl, commit $(git rev-parse HEAD 2>/dev/null || echo unknown).

Install:    ./install.sh                   standalone and desktop entry under ~/.local,
                                           CLAP plugin as ~/.clap/kabl.clap
            ./install.sh --prefix DIR --clap-dir DIR2    elsewhere
            ./install.sh --uninstall       removes exactly those files (never your sounds)
            The plugin finds the factory content only when installed under ~/.local,
            /usr/local or /usr. With another --prefix, set KABL_FACTORY_DIR and
            KABL_FACTORY_COMPOSITES_DIR for your host.
REAPER:     REAPER searches ~/.clap for CLAP plugins by default. If kabl does not appear,
            rescan plugins in REAPER's Preferences (Plug-ins > CLAP).
Run:        ./bin/kabl-ui                  (opens the sound browser)
            ./bin/kabl-ui --size 1280x800  (smaller window)
Factory sounds: share/kabl/patches (read-only; Save As makes your own copy).
Factory composites: share/kabl/factory-composites (read-only; inserting one embeds a copy in the patch).
Search order:   the override variable, then ../share/kabl from the running program (for a plugin,
                the DAW), then \$XDG_DATA_DIRS (default /usr/local/share and /usr/share), then
                \$XDG_DATA_HOME/kabl, then ~/.local/share/kabl.
Your sounds:    \$XDG_DATA_HOME/kabl/sounds, usually ~/.local/share/kabl/sounds
                (favorites and recents: ~/.local/share/kabl/library.json).
Logs:           ~/.local/state/kabl/logs/kabl.log (INFO and above; up to 4 MiB rotated).
                KABL_LOG=debug ./bin/kabl-ui (or --log-level debug) adds detail;
                KABL_LOG_DIR=<dir> puts them elsewhere. The status bar's Log button copies the path.
Overrides:      KABL_FACTORY_DIR=<dir>, KABL_FACTORY_COMPOSITES_DIR=<dir>, KABL_USER_DIR=<dir>.
Needs: ALSA (libasound2), X11 or Wayland with OpenGL, libxkbcommon-x11.
TXT
tar -C "$OUT" -czf "$OUT/$NAME.tar.gz" "$NAME"
echo "$OUT/$NAME.tar.gz"
