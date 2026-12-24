# kabl directories

All directories are resolved in `crates/ui/src/paths.rs`. An environment variable that is set but empty counts as unset. An override wins on every platform.

| What | Override | Linux | Windows |
|---|---|---|---|
| User library (`sounds/`, `composites/`, `library.json`, installed modules) | `KABL_USER_DIR` | `$XDG_DATA_HOME/kabl`, else `~/.local/share/kabl` | `<Documents>\kabl` |
| Config and themes (`settings.toml`, `themes/`) | `KABL_CONFIG_DIR` | `$XDG_CONFIG_HOME/kabl`, else `~/.config/kabl` | `<Documents>\kabl` |
| Logs (`kabl.log`) | `KABL_LOG_DIR`, else `KABL_USER_DIR\logs` | `$XDG_STATE_HOME/kabl/logs`, else `~/.local/state/kabl/logs` | `%LOCALAPPDATA%\kabl\logs` |
| Factory sounds | `KABL_FACTORY_DIR` | `<exe>/../share/kabl/patches`, then each `$XDG_DATA_DIRS/kabl/patches` (default `/usr/local/share:/usr/share`), then the checkout's packed `patches/` (development builds), then `$XDG_DATA_HOME/kabl/patches`, then `~/.local/share/kabl/patches` | `<exe dir>\share\kabl\patches`, then the checkout's packed `patches/`, then `<Program Files>\kabl\share\kabl\patches` |
| Factory composites | `KABL_FACTORY_COMPOSITES_DIR` | `<exe>/../share/kabl/factory-composites`, then each `$XDG_DATA_DIRS/kabl/factory-composites`, then the checkout's `composites/`, then `$XDG_DATA_HOME/kabl/factory-composites`, then `~/.local/share/kabl/factory-composites` | `<exe dir>\share\kabl\factory-composites`, then the checkout's `composites/`, then `<Program Files>\kabl\share\kabl\factory-composites` |

The first factory candidate that is a directory wins, so with both a system copy (`/usr/share/kabl`) and a home copy, the system copy wins. `<Program Files>` is `%ProgramW6432%`, else `%ProgramFiles%`. A variable that is unset adds no candidate.

## Documents

The standalone and every plugin instance share the user library and the config. A Microsoft Store (MSIX) build redirects new files under `AppData` into a private folder of its own, so it would not share them with the plugins installed from GitHub; a packaged app writes elsewhere in the user's profile as any app does. Hence `<Documents>\kabl` on Windows. Logs stay in `%LOCALAPPDATA%\kabl\logs`: nothing else reads them.

- `<Documents>` comes from the Known Folder API (`SHGetKnownFolderPath(FOLDERID_Documents)`), never a fixed path, so a redirected Documents folder and OneDrive's Known Folder Move are followed. Without an answer: `%USERPROFILE%\Documents`.
- OneDrive Files On-Demand: an online-only file is downloaded when it is opened, so a library scan may download sounds, and offline those files fail to open.
- Windows Security's Controlled folder access (off by default) protects Documents and can block an app it does not trust from writing there. The user allows `kabl-ui.exe` (and the host, for a plugin) under Ransomware protection.

### Copy from `%APPDATA%\kabl`

Builds before this kept both folders in `%APPDATA%\kabl`. The first `user_dir()` or `config_dir()` of a process copies it once to `<Documents>\kabl` (`paths::migrate`), on Windows only and only when neither `KABL_USER_DIR` nor `KABL_CONFIG_DIR` is set:

- The old folder is never changed or deleted; it stays as a backup.
- A file that already exists in the new folder is never overwritten. Each file is written under a temporary name in its folder, then linked (or, without hard links, renamed) into place, so the app and a plugin starting together are safe.
- `library.json` (`patch_recents`) and `settings.toml` (`folders`) hold absolute paths; their copies have the old root replaced by the new one. Sounds, favorites, recents and composites are stored by id, not by path.
- When everything is copied, `.migrated-from-appdata` (holding the old path) is written in the new folder; from then on nothing is copied, so a sound deleted later does not come back.
- On an error the rest is still copied and the error is logged as a warning; no marker is written, so the next start tries again. Start-up never fails because of it.

## Fallbacks

- Linux without `HOME`: the current directory (`./.local/share/kabl` and so on), as before.
- Windows without the Known Folder: `%USERPROFILE%\Documents`. Without `%LOCALAPPDATA%`: `%USERPROFILE%\AppData\Local`. The copy's source without `%APPDATA%`: `%USERPROFILE%\AppData\Roaming\kabl`.
- Windows without `USERPROFILE` as well: the lookup returns a `PathsError` ("cannot locate the Documents folder"). The plain functions (`user_dir`, `config_dir`, `log_dir`) report it on stderr and through `log::error!`, then use `<temp dir>\kabl` instead of panicking. The current directory is not used: it may be `System32` or the host's folder.

## Plugins

In a plugin, `current_exe()` is the host's binary (the DAW), not kabl, so nothing is found next to the executable. A plugin finds the factory content where kabl's own installs put it:

- Linux: under `/usr/local/share` or `/usr/share` (`$XDG_DATA_DIRS`), or in `$XDG_DATA_HOME/kabl`, then `~/.local/share/kabl`, where `install.sh` puts it by default (it does not read `XDG_DATA_HOME`, so both are searched). With another `--prefix`, only the overrides find it.
- Windows: `<Program Files>\kabl\share\kabl`. The installer's wizard offers no other folder (`DisableDirPage=yes`); plugins copied by hand from the portable zip need `share\kabl` copied there too.
- Windows, after `setup.exe /DIR=<dir>`: `kabl-ui.exe` finds its content in `<dir>\share\kabl`, next to itself; a plugin does not look there. Set `KABL_FACTORY_DIR` to `<dir>\share\kabl\patches` and `KABL_FACTORY_COMPOSITES_DIR` to `<dir>\share\kabl\factory-composites` where the host can see them.

Elsewhere, set `KABL_FACTORY_DIR` and `KABL_FACTORY_COMPOSITES_DIR`. The checkout's copy comes before the install locations, so a development build on a machine with kabl installed keeps using the checkout.

## Microsoft Store app

The Store app (MSIX) uses the same library and config folder as the installed app and the plugins,
`<Documents>\kabl`, which MSIX does not virtualize; `%APPDATA%\kabl` is read only as the source of
the one-time copy (above). Its logs are in `%LOCALAPPDATA%\kabl\logs` as the table says, but
MSIX gives the package a private copy of that folder, deleted on uninstall
(`packaging/windows/README.md`, "Microsoft Store (MSIX)").
Its factory content is in the package folder, `<exe dir>\share\kabl\...`, as in the table.
`crates/ui/tests/store_msix.rs` fails if the manifest declares a virtualization exception or if
the library or config move under AppData.

## Empty overrides

An empty `KABL_USER_DIR`, `KABL_FACTORY_DIR` or `KABL_FACTORY_COMPOSITES_DIR` counts as unset. Before, it was used as an empty path.

## Not used yet

There is no cache directory. When one is added it belongs under `%LOCALAPPDATA%\kabl` on Windows and `$XDG_CACHE_HOME/kabl` on Linux, in `paths.rs`.

The installer (W9) must place factory content at `<install dir>\share\kabl\patches` and `<install dir>\share\kabl\factory-composites`, next to the executable.
