# kabl directories

All directories are resolved in `crates/ui/src/paths.rs`. An environment variable that is set but empty counts as unset. An override wins on every platform.

| What | Override | Linux | Windows |
|---|---|---|---|
| User library (`sounds/`, `composites/`, `library.json`, installed modules) | `KABL_USER_DIR` | `$XDG_DATA_HOME/kabl`, else `~/.local/share/kabl` | `%APPDATA%\kabl` |
| Config and themes (`settings.toml`, `themes/`) | `KABL_CONFIG_DIR` | `$XDG_CONFIG_HOME/kabl`, else `~/.config/kabl` | `%APPDATA%\kabl` |
| Logs (`kabl.log`) | `KABL_LOG_DIR`, else `KABL_USER_DIR\logs` | `$XDG_STATE_HOME/kabl/logs`, else `~/.local/state/kabl/logs` | `%LOCALAPPDATA%\kabl\logs` |
| Factory sounds | `KABL_FACTORY_DIR` | `<exe>/../share/kabl/patches`, then each `$XDG_DATA_DIRS/kabl/patches` (default `/usr/local/share:/usr/share`), then the checkout's packed `patches/` (development builds) | `<exe dir>\share\kabl\patches`, then the checkout's packed `patches/` |
| Factory composites | `KABL_FACTORY_COMPOSITES_DIR` | `<exe>/../share/kabl/factory-composites`, then each `$XDG_DATA_DIRS/kabl/factory-composites`, then the checkout's `composites/` | `<exe dir>\share\kabl\factory-composites`, then the checkout's `composites/` |

The first factory candidate that is a directory wins.

## Fallbacks

- Linux without `HOME`: the current directory (`./.local/share/kabl` and so on), as before.
- Windows without `%APPDATA%`: `%USERPROFILE%\AppData\Roaming`. Without `%LOCALAPPDATA%`: `%USERPROFILE%\AppData\Local`.
- Windows with neither: the lookup returns a `PathsError` ("cannot locate the %APPDATA% folder"). The plain functions (`user_dir`, `config_dir`, `log_dir`) report it on stderr and through `log::error!`, then use `<temp dir>\kabl` instead of panicking. The current directory is not used: it may be `System32` or the host's folder.

## Plugins on Windows

In a plugin DLL, `current_exe()` is the host's binary (the DAW), not kabl, so factory content next to the executable is never found there. Until the installer (W9) decides the layout (a fixed install directory, or the DLL's own path), only the `KABL_FACTORY_DIR` and `KABL_FACTORY_COMPOSITES_DIR` overrides find factory content in a plugin.

## Microsoft Store app

The Store app (MSIX) uses the same folders as the installed app and the plugins: its manifest
excludes `%APPDATA%\kabl` and `%LOCALAPPDATA%\kabl` from MSIX file virtualization, so new files
there are not moved to the package's private copy (`packaging/windows/README.md`, "Microsoft Store
(MSIX)"). Its factory content is in the package folder, `<exe dir>\share\kabl\...`, as in the
table. `crates/ui/tests/store_msix.rs` fails if the Windows folders that `paths.rs` resolves change
without the manifest.

## Empty overrides

An empty `KABL_USER_DIR`, `KABL_FACTORY_DIR` or `KABL_FACTORY_COMPOSITES_DIR` counts as unset. Before, it was used as an empty path.

## Not used yet

There is no cache directory. When one is added it belongs under `%LOCALAPPDATA%\kabl` on Windows and `$XDG_CACHE_HOME/kabl` on Linux, in `paths.rs`.

The installer (W9) must place factory content at `<install dir>\share\kabl\patches` and `<install dir>\share\kabl\factory-composites`, next to the executable.
