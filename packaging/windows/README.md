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

It shows `LICENSE` (GPL-3.0-or-later) before installing. It changes no `PATH` and writes no
registry keys beyond Inno Setup's uninstall entry. An upgrade replaces the factory content
and the VST3 bundle whole. The uninstaller removes exactly what was installed; user data in
`%APPDATA%\kabl` (sounds, library, config) and `%LOCALAPPDATA%\kabl` (logs) is never touched.
The `AppId` in `kabl.iss` must never change: Windows matches upgrades by it.

## CI checks

`installer/test-install.ps1` runs on the runner after the build, one step per check:

- `install`: silent install (`/VERYSILENT /SUPPRESSMSGBOXES`), then every file above exists.
- `zip`: the zip's file list equals the installed one.
- `launch`: the installed `kabl-ui.exe` starts on Mesa's software OpenGL (its DLLs copied
  beside the exe for the run, then removed), and within 120 s its log shows `start kabl-ui`
  and `factory sounds:` at the installed `share\kabl\patches`; then it is stopped. A crash,
  a timeout or "not found" fails the step.
- `upgrade`: marker files in `%APPDATA%\kabl` and `%LOCALAPPDATA%\kabl`, install again,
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
Capabilities: `runFullTrust`, `unvirtualizedResources` and `microphone` (audio input).
`crates/ui/tests/store_msix.rs` checks the manifest.

The logos in `msix/Assets/` are the 256 px Linux icon scaled down, transparency kept
(ImageMagick 6), run from the repository root:

```sh
for a in Square44x44Logo:44 Square150x150Logo:150 StoreLogo:50; do
  convert packaging/linux/logo/hicolor/256x256/apps/kabl.png -resize ${a#*:}x${a#*:} -strip \
    packaging/windows/msix/Assets/${a%%:*}.png
done
```

### AppData is shared with the plugins

kabl keeps your sounds, `library.json`, settings and themes in `%APPDATA%\kabl` and its logs
in `%LOCALAPPDATA%\kabl\logs` (`docs/windows/PATHS.md`). The plugins run inside the DAW, which
is not packaged, and use the same folders. By default a packaged app on Windows 10 1903 and later
writes every new file and folder under AppData to a private copy that only the app sees and that
is deleted on uninstall; changes to files that already exist go to the real ones
(https://learn.microsoft.com/windows/msix/desktop/flexible-virtualization). A sound saved in the
Store app would then be missing in the plugins, and an uninstall would delete it.

So the manifest turns that off for kabl's two folders: `virtualization:ExcludedDirectories`
lists `$(KnownFolder:RoamingAppData)\kabl` and `$(KnownFolder:LocalAppData)\kabl` (Windows 11
and later), and `desktop6:FileSystemWriteVirtualization` is `disabled` for older Windows 10,
where it covers all of AppData. Both need the restricted capability `unvirtualizedResources`
(https://learn.microsoft.com/windows/apps/package-and-deploy/app-capability-declarations).
`store_msix.rs` fails if the folders in `paths.rs` change without the manifest.

Microsoft describes `unvirtualizedResources` as meant for certain desktop games, and every
restricted capability needs a written reason at submission. Text for Partner Center:

> kabl's standalone app shares its user library (saved sounds, favorites, settings, logs) with
> the kabl VST3 and CLAP plugins, which are installed separately and run inside DAW processes
> outside the package. Both use %APPDATA%\kabl and %LOCALAPPDATA%\kabl, so the app excludes
> only those two folders from file system virtualization, and the user keeps their sounds when
> the app is uninstalled.

If the Store refuses it: remove the capability and both `FileSystemWriteVirtualization`
declarations and update `store_msix.rs`. The Store app then keeps its own private library, not
shared with the plugins and removed on uninstall, so these lines become false and must change:

- `msix/stage.sh`, the README text: "The app and the plugins share your sounds, favorites and
  settings." and "Uninstalling the app leaves your sounds and logs in place." (the app still
  sees the "Your sounds" and "Logs" paths there, but the files are in its private copy);
- `CHANGELOG.md`, the MSIX entry: "shared with the VST3 and CLAP plugins and kept on
  uninstall";
- `docs/windows/PATHS.md`, "Microsoft Store app";
- this section and "CI check" below; `msix/test-msix.ps1` fails by design, so it goes or
  checks the opposite.

### CI check

`windows-installer` builds the Store `kabl-ui.exe` after the installer checks, stages and packs
the package, uploads it as `kabl-windows-msix`, and runs `msix/test-msix.ps1`, which needs
Windows 11 (build 22000 or later) and fails on older Windows: developer mode on, the real
`%APPDATA%\kabl` and `%LOCALAPPDATA%\kabl` deleted (an existing file would be written in place
anyway), the staged folder registered (`Add-AppxPackage -Register`) and started through its app
id on Mesa's OpenGL (explorer starts it, so the script's environment does not reach it and Mesa
uses its default driver). Within 120 s the real `kabl.log` must show `start kabl-ui` and the
package's factory sounds (`share\kabl\patches` in the staged folder), and the real
`library.json` (written at the first launch) must exist. The app must still be running 5 s
later; then it is stopped, and only then are the package's private copies under
`%LOCALAPPDATA%\Packages\stcksmsh.Kabl_7heyjfhdwbq50\LocalCache` looked for: there must be
none. Then the package is removed.

Not covered by CI: Store certification and the capability's approval, signing, an install from
the Store or from the signed `.msix`, and the Windows 10 behaviour before Windows 11 (the check
runs on Windows 11 only and tests `ExcludedDirectories`, not the `desktop6` form).
