# Windows packaging

- `vst3/`: builds `kabl.vst3` from the CLAP with clap-wrapper (CI job `windows-vst3`).
- `installer/`: the Inno Setup installer and the portable zip (CI job `windows-installer`).
- `msix/`: the Microsoft Store package of the standalone app (also job `windows-installer`).
- `cpp-notices.md`: licences of the C++ libraries in `kabl.vst3`, appended to
  `THIRD-PARTY-NOTICES.md` by `packaging/gen-notices.py`.

## Installer and zip

CI job `windows-installer` builds both on `windows-latest` from its own release build
(`kabl-ui.exe`, `kabl_clap.dll`, and `kabl.exe`, which only packs the factory sounds and is not
shipped) and the `windows-vst3` job's bundle (`kabl-windows-vst3`), and uploads them as `kabl-windows-installer`
(`kabl-<version>-windows-x64-setup.exe`) and `kabl-windows-zip` (`kabl-<version>-windows-x64.zip`).
Neither is code-signed.

1. `installer/stage.sh BIN_DIR VST3_DIR [OUT]` (Git Bash, repository root) writes the package
   folder `kabl-<version>-windows-x64/`, with the factory sounds packed by `kabl.exe pack-tree`,
   and zips it. The folder's layout is listed at the top of the script.
2. `iscc /DAppVersion=<version> /DStageDir=<that folder> /DOutputDir=<dir> installer\kabl.iss`
   builds the installer from the same folder, so both hold the same files.

The kabl icon (`crates/ui/assets/windows/kabl.ico`) is embedded in `kabl-ui.exe` by `crates/ui/build.rs`; the
setup program uses it (`SetupIconFile`), and the Start menu entry and uninstall entry show the exe's icon.

What the installer does (per machine, needs admin):

| Installed to | From the package |
| --- | --- |
| `C:\Program Files\kabl` | `kabl-ui.exe`, `share\kabl\patches`, `share\kabl\factory-composites`, licences, `README.txt` |
| `%CommonProgramFiles%\VST3\kabl.vst3` | `VST3\kabl.vst3` (the bundle) |
| `%CommonProgramFiles%\CLAP\kabl.clap` | `CLAP\kabl.clap` |
| Start menu | `kabl`, starting `kabl-ui.exe` |

The wizard does not let the folder be chosen (`DisableDirPage=yes`, `UsePreviousAppDir=no`): a
plugin runs inside the DAW, so it cannot look next to itself, and searches `Program Files\kabl\share\kabl` for the
factory content after `KABL_FACTORY_DIR` / `KABL_FACTORY_COMPOSITES_DIR` and `share\kabl` next to
the running program (`docs/windows/PATHS.md`). With the portable zip, plugins copied by hand need
`share\kabl` copied to `C:\Program Files\kabl\share\kabl`, or those variables.

`setup.exe /DIR=<dir>` still installs to another folder. `kabl-ui.exe` then finds its content next
to itself, but the plugins do not find that folder: set `KABL_FACTORY_DIR` to
`<dir>\share\kabl\patches` and `KABL_FACTORY_COMPOSITES_DIR` to
`<dir>\share\kabl\factory-composites` where the host can see them.

It shows `LICENSE` (GPL-3.0-or-later) before installing. It changes no `PATH` and writes no
registry keys beyond Inno Setup's uninstall entry. An upgrade replaces the factory content
and the VST3 bundle whole. The uninstaller removes exactly what was installed; user data in
`Documents\kabl` (sounds, library, config), the copy builds before it kept in `%APPDATA%\kabl`
and `%LOCALAPPDATA%\kabl` (logs) is never touched (docs/windows/PATHS.md).
The `AppId` in `kabl.iss` must never change: Windows matches upgrades by it.

## CI checks

`installer/test-install.ps1` runs on the runner after the build, one step per check:

- `install`: silent install (`/VERYSILENT /SUPPRESSMSGBOXES`), then every file above exists.
- `zip`: the zip's file list equals the installed one.
- `launch`: the installed `kabl-ui.exe` starts on Mesa's software OpenGL (its DLLs copied
  beside the exe for the run, then removed), and within 120 s its log shows `start kabl-ui`
  and `factory sounds:` at the installed `share\kabl\patches`; then it is stopped. A crash,
  a timeout or "not found" fails the step.
- `upgrade`: marker files in `Documents\kabl`, `%APPDATA%\kabl` and `%LOCALAPPDATA%\kabl`, install again,
  uninstall; the installed files are gone and the markers remain.

Not covered by CI (a VM pass): a user name with spaces or non-ASCII letters, hosts finding
the plugins after a fresh install, and the interactive wizard. For the Store package, see below.

## Microsoft Store (MSIX)

The Store package holds the standalone app only: `kabl-ui.exe` built with
`--features asio,store` (the plugins note and the "Install plugins..." menu item,
`crates/ui/src/store.rs`), the factory sounds and composites, the licences and `README.txt`.
The VST3 and CLAP plugins are not in it; they come from the installer above, linked from
https://kostavukicevic.com/kabl/win-plugins/.

1. `msix/stage.sh BIN_DIR [OUT]` (Git Bash, repository root) writes `kabl-<version>-msix/`
   from the Store build of `kabl-ui.exe` and `kabl.exe` (packs the factory sounds, not shipped).
   The layout is listed at the top of the script. The manifest is `msix/AppxManifest.xml.in`
   with the version filled in: Cargo.toml's `X.Y.Z` as `X.Y.Z.0`, since MSIX versions have
   four numbers and the Store requires the last to be 0. Any other Cargo.toml version
   (`1.0.0-rc.1`) is refused.
2. `makeappx pack /d <that folder> /p kabl-<version>-x64.msix /o` (Windows SDK) packs it.

The package is not signed: the Store signs what is submitted to it. Installing the `.msix`
outside the Store needs a signature trusted by the machine.

Identity, from Partner Center, fixed: name `stcksmsh.Kabl`, publisher
`CN=055D339A-E7FC-4D9E-A433-6DE91082B0F0` (display name `stcksmsh`), package family name
`stcksmsh.Kabl_7heyjfhdwbq50`, Store name `Kabl`. x64, Windows 10 1903 (10.0.18362) or later.
Capabilities: `runFullTrust` and `microphone` (audio input).
`crates/ui/tests/store_msix.rs` checks the manifest.

The logos in `msix/Assets/` are the 256 px Linux icon scaled down, transparency kept
(ImageMagick 6), run from the repository root:

```sh
for a in Square44x44Logo:44 Square150x150Logo:150 StoreLogo:50; do
  convert packaging/linux/logo/hicolor/256x256/apps/kabl.png -resize ${a#*:}x${a#*:} -strip \
    packaging/windows/msix/Assets/${a%%:*}.png
done
```

### User data is in Documents, shared with the plugins

kabl keeps your sounds, `library.json`, settings and themes in `<Documents>\kabl` and its logs in
`%LOCALAPPDATA%\kabl\logs` (`docs/windows/PATHS.md`). The plugins run inside the DAW, which is not
packaged, and use the same folders. A packaged app on Windows 10 1903 and later writes every new
file and folder under AppData to a private copy that only the app sees and that is deleted on
uninstall (https://learn.microsoft.com/windows/msix/desktop/flexible-virtualization). That is why
the library is not in AppData: Documents is not virtualized, so a sound saved in the Store app
shows up in the plugins, and an uninstall leaves it. The manifest declares no virtualization
exception and no `unvirtualizedResources` capability. `store_msix.rs` fails if one comes back, and
if `paths.rs` moves the library or config under AppData.

The logs are virtualized: the Store app's `kabl.log` is in
`%LOCALAPPDATA%\Packages\stcksmsh.Kabl_7heyjfhdwbq50\LocalCache\Local\kabl\logs`, which the app
sees as `%LOCALAPPDATA%\kabl\logs`, and goes away on uninstall. Nothing else reads them.

### CI check

`windows-installer` builds the Store `kabl-ui.exe` after the installer checks, stages and packs
the package, uploads it as `kabl-windows-msix`, and runs `msix/test-msix.ps1`: developer mode on,
`<Documents>\kabl`, the real `%APPDATA%\kabl` and `%LOCALAPPDATA%\kabl` deleted (an existing file
would be written in place anyway), the staged folder registered (`Add-AppxPackage -Register`) and
started through its app id on Mesa's OpenGL (explorer starts it, so the script's environment does
not reach it and Mesa uses its default driver). Within 120 s `kabl.log` must show `start kabl-ui`
and the package's factory sounds (`share\kabl\patches` in the staged folder), and
`<Documents>\kabl\library.json` (written at the first launch) must exist. The log is looked for in
the real `%LOCALAPPDATA%\kabl\logs` and in the package's private copy, because it is virtualized;
that it lands there is not a failure. The app must still be running 5 s later; then it is stopped,
and only then it is checked that nothing of the user's data is in the private
`LocalCache\Roaming\kabl`, in the private `LocalCache\Local\kabl` outside `logs`, or in the real
`%APPDATA%\kabl`. Then the package is removed.

Not covered by CI: Store certification and the capability's approval, signing, an install from
the Store or from the signed `.msix`, and the Windows 10 behaviour.
