#!/usr/bin/env bash
# Stages the Microsoft Store (MSIX) package of kabl-ui (packaging/windows/README.md). Run from
# the repository root in Git Bash on Windows, after the release builds:
#
#   packaging/windows/msix/stage.sh BIN_DIR [OUT]
#
# BIN_DIR holds kabl-ui.exe (built with --features asio,store) and kabl.exe (packs the factory
# sounds and is not shipped). The plugins are not in this package. Writes, in OUT (default
# target/dist):
#
#   kabl-<version>-msix/
#     AppxManifest.xml                     AppxManifest.xml.in with the version filled in
#     Assets/*.png                         tile and Store logos
#     kabl-ui.exe                          standalone, Store build
#     share/kabl/patches/...               factory sounds as .kabl files, packed from patches/
#     share/kabl/factory-composites/...    factory composites, copied from composites/
#     LICENSE, COPYRIGHT, TRADEMARKS.md, THIRD-PARTY-NOTICES.md, ASSET-LICENSES.md, README.txt
#
# The version is Cargo.toml's X.Y.Z as X.Y.Z.0 (the Store requires revision 0). Prints the
# staged folder's path. makeappx (Windows SDK) packs it.
set -euo pipefail
bin=${1:?usage: stage.sh BIN_DIR [OUT]}
OUT=${2:-target/dist}
here=packaging/windows/msix
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
if ! [[ $VERSION =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    echo "stage.sh: Cargo.toml version \"$VERSION\" is not X.Y.Z; MSIX needs four numbers" >&2
    exit 1
fi
dir="$OUT/kabl-$VERSION-msix"
rm -rf "$dir"
mkdir -p "$dir/share/kabl"
cp "$bin/kabl-ui.exe" "$dir/"
cp -r "$here/Assets" "$dir/Assets"
sed "s/@VERSION@/$VERSION.0/" "$here/AppxManifest.xml.in" > "$dir/AppxManifest.xml"
cp LICENSE COPYRIGHT TRADEMARKS.md THIRD-PARTY-NOTICES.md ASSET-LICENSES.md "$dir/"
"$bin/kabl.exe" pack-tree patches "$dir/share/kabl/patches"
cp -r composites "$dir/share/kabl/factory-composites"
# CRLF so Notepad on older Windows shows the lines.
sed 's/$/\r/' > "$dir/README.txt" <<TXT
kabl $VERSION (Microsoft Store build, Windows x64), built from $(git rev-parse --short HEAD).
License: kabl-ui.exe GPL-3.0-only (LICENSE; owner and notice: COPYRIGHT; name and logo:
TRADEMARKS.md; third parties and assets: THIRD-PARTY-NOTICES.md, ASSET-LICENSES.md).
ASIO: kabl-ui.exe plays through ASIO drivers. It is built with the Steinberg ASIO SDK 2.3.4
(2025-10-15), used under the GNU GPL version 3 only, so kabl-ui.exe is distributed under
GPL-3.0-only. ASIO SDK (c) 2025, Steinberg Media Technologies GmbH. Corresponding Source for the
SDK: https://download.steinberg.net/sdk_downloads/ASIO-SDK_2.3.4_2025-10-15.zip
(SHA-256 d5ebf0c20dd2c5f43771fd0c1418f4b361bf52434ee670097cfa6b3a335e2eca).
ASIO is a registered trademark of Steinberg Media Technologies GmbH.
VST is a registered trademark of Steinberg Media Technologies GmbH.
Source code for this exact build: https://github.com/stcksmsh/kabl, commit $(git rev-parse HEAD).

This package is the standalone app only. The VST3 and CLAP plugins are a separate download:
https://kostavukicevic.com/kabl/win-plugins/ (also the settings menu's Install plugins...).
The app and the plugins share your sounds, favorites and settings.
Factory sounds: share\\kabl\\patches (read-only; Save As makes your own copy).
Factory composites: share\\kabl\\factory-composites (read-only; inserting one embeds a copy in the patch).
Your sounds:    Documents\\kabl\\sounds (favorites and recents: Documents\\kabl\\library.json).
Logs:           %LOCALAPPDATA%\\kabl\\logs\\kabl.log (INFO and above; up to 4 MiB rotated). Windows
                keeps the Store app's copy of this folder private to it; the status bar's Log
                button shows the path the app sees.
                KABL_LOG=debug adds detail; KABL_LOG_DIR=<dir> puts them elsewhere. The status
                bar's Log button copies the path.
Overrides:      KABL_FACTORY_DIR=<dir>, KABL_FACTORY_COMPOSITES_DIR=<dir>, KABL_USER_DIR=<dir>.
Uninstalling the app leaves your sounds and settings in Documents\\kabl.
TXT
echo "$dir"
