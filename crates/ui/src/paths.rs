//! Every directory kabl reads or writes, resolved in one place. See `docs/windows/PATHS.md`.
//!
//! This file is compiled into two crates (`kabl-ui` as `library::paths`, `kabl-standalone` as
//! `paths`) because the standalone crate is below the UI crate and needs the log directory.
//! It therefore uses only `std`.
//!
//! The `*_in` functions are pure: they take the platform, an environment lookup and the Windows
//! Documents folder, so both platforms are tested on any host. The plain functions use the host,
//! the real environment and the Known Folder API. An environment variable that is set but empty
//! counts as unset.

use std::ffi::OsString;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Once, OnceLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Unix,
    Windows,
}

pub const HOST: Os = if cfg!(windows) { Os::Windows } else { Os::Unix };

/// Environment lookup.
pub type Vars<'a> = &'a dyn Fn(&str) -> Option<OsString>;

/// No usable base directory could be found.
#[derive(Debug, PartialEq, Eq)]
pub struct PathsError(pub &'static str);

impl fmt::Display for PathsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot locate the {} folder", self.0)
    }
}

impl std::error::Error for PathsError {}

fn var(vars: Vars, key: &str) -> Option<PathBuf> {
    vars(key).filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn home(vars: Vars) -> PathBuf {
    var(vars, "HOME").unwrap_or_else(|| PathBuf::from("."))
}

/// The user's home folder: `HOME`, on Windows `USERPROFILE`. `None` when it is not set, so the
/// caller can pick its own fallback.
pub fn home_dir_in(os: Os, vars: Vars) -> Option<PathBuf> {
    var(
        vars,
        if os == Os::Windows {
            "USERPROFILE"
        } else {
            "HOME"
        },
    )
}

pub fn home_dir() -> Option<PathBuf> {
    home_dir_in(HOST, &real)
}

/// `%APPDATA%`, else `%USERPROFILE%\AppData\Roaming`.
fn roaming(vars: Vars) -> Result<PathBuf, PathsError> {
    var(vars, "APPDATA")
        .or_else(|| var(vars, "USERPROFILE").map(|p| p.join("AppData").join("Roaming")))
        .ok_or(PathsError("%APPDATA%"))
}

/// `documents` (the Known Folder), else `%USERPROFILE%\Documents`.
fn documents_in(vars: Vars, documents: Option<&Path>) -> Result<PathBuf, PathsError> {
    documents
        .map(Path::to_path_buf)
        .or_else(|| var(vars, "USERPROFILE").map(|p| p.join("Documents")))
        .ok_or(PathsError("Documents"))
}

/// `%LOCALAPPDATA%`, else `%USERPROFILE%\AppData\Local`.
fn local(vars: Vars) -> Result<PathBuf, PathsError> {
    var(vars, "LOCALAPPDATA")
        .or_else(|| var(vars, "USERPROFILE").map(|p| p.join("AppData").join("Local")))
        .ok_or(PathsError("%LOCALAPPDATA%"))
}

/// User library root: `KABL_USER_DIR`, else `$XDG_DATA_HOME/kabl`, else `~/.local/share/kabl`
/// (Windows: `<Documents>\kabl`).
pub fn user_dir_in(os: Os, vars: Vars, documents: Option<&Path>) -> Result<PathBuf, PathsError> {
    if let Some(d) = var(vars, "KABL_USER_DIR") {
        return Ok(d);
    }
    match os {
        Os::Unix => Ok(var(vars, "XDG_DATA_HOME")
            .map(|d| d.join("kabl"))
            .unwrap_or_else(|| home(vars).join(".local/share/kabl"))),
        Os::Windows => Ok(documents_in(vars, documents)?.join("kabl")),
    }
}

/// Config and themes: `KABL_CONFIG_DIR`, else `$XDG_CONFIG_HOME/kabl`, else `~/.config/kabl`
/// (Windows: `<Documents>\kabl`, shared with the user library).
pub fn config_dir_in(os: Os, vars: Vars, documents: Option<&Path>) -> Result<PathBuf, PathsError> {
    if let Some(d) = var(vars, "KABL_CONFIG_DIR") {
        return Ok(d);
    }
    match os {
        Os::Unix => Ok(var(vars, "XDG_CONFIG_HOME")
            .map(|d| d.join("kabl"))
            .unwrap_or_else(|| home(vars).join(".config/kabl"))),
        Os::Windows => Ok(documents_in(vars, documents)?.join("kabl")),
    }
}

/// Logs: `KABL_LOG_DIR`, else `KABL_USER_DIR/logs`, else `$XDG_STATE_HOME/kabl/logs`, else
/// `~/.local/state/kabl/logs` (Windows: `%LOCALAPPDATA%\kabl\logs`).
pub fn log_dir_in(os: Os, vars: Vars) -> Result<PathBuf, PathsError> {
    if let Some(d) = var(vars, "KABL_LOG_DIR") {
        return Ok(d);
    }
    if let Some(d) = var(vars, "KABL_USER_DIR") {
        return Ok(d.join("logs"));
    }
    match os {
        Os::Unix => Ok(var(vars, "XDG_STATE_HOME")
            .map(|d| d.join("kabl").join("logs"))
            .unwrap_or_else(|| home(vars).join(".local/state/kabl/logs"))),
        Os::Windows => Ok(local(vars)?.join("kabl").join("logs")),
    }
}

/// Where an installed build keeps factory content `sub`, best first. `exe_dir` is the
/// executable's directory. Unix: `<exe>/../share/kabl/<sub>`, then `$XDG_DATA_DIRS/kabl/<sub>`.
/// Windows: `<exe>\share\kabl\<sub>`.
pub fn factory_candidates_in(
    os: Os,
    vars: Vars,
    exe_dir: Option<&Path>,
    sub: &str,
) -> Vec<PathBuf> {
    let mut out = Vec::new();
    match os {
        Os::Unix => {
            if let Some(bin) = exe_dir {
                out.push(bin.join("../share/kabl").join(sub));
            }
            let data_dirs = vars("XDG_DATA_DIRS")
                .and_then(|s| s.into_string().ok())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
            out.extend(
                data_dirs
                    .split(':')
                    .map(|d| Path::new(d).join("kabl").join(sub)),
            );
        }
        Os::Windows => {
            if let Some(bin) = exe_dir {
                out.push(bin.join("share").join("kabl").join(sub));
            }
        }
    }
    out
}

/// Every factory directory tried after the override, best first: [`factory_candidates_in`],
/// then `dev` (the source checkout's copy), then where kabl's installers put `sub`: Unix
/// `$XDG_DATA_HOME/kabl/<sub>`, then `$HOME/.local/share/kabl/<sub>` (`install.sh` ignores
/// `XDG_DATA_HOME`); Windows `<ProgramW6432, else ProgramFiles>\kabl\share\kabl\<sub>`. A
/// plugin needs these, since its executable is the host's; they come after `dev` so a development
/// build on a machine with kabl installed keeps using the checkout.
pub fn factory_search_in(
    os: Os,
    vars: Vars,
    exe_dir: Option<&Path>,
    sub: &str,
    dev: PathBuf,
) -> Vec<PathBuf> {
    let mut out = factory_candidates_in(os, vars, exe_dir, sub);
    out.push(dev);
    let installed = match os {
        Os::Unix => {
            let xdg = var(vars, "XDG_DATA_HOME");
            let home = var(vars, "HOME")
                .map(|h| h.join(".local/share"))
                .filter(|h| xdg.as_ref() != Some(h));
            [xdg, home]
        }
        Os::Windows => [
            var(vars, "ProgramW6432")
                .or_else(|| var(vars, "ProgramFiles"))
                .map(|d| d.join("kabl").join("share")),
            None,
        ],
    };
    let installed = installed.into_iter().flatten();
    out.extend(installed.map(|d| d.join("kabl").join(sub)));
    out
}

/// The directory when no base folder exists (Windows without `USERPROFILE` and the folder it
/// needs: Documents, `APPDATA` or `LOCALAPPDATA`): `<tmp>/kabl`. The current directory could be
/// `System32` or the host's folder. The failure is reported on stderr and to the `log` crate.
pub fn or_temp(r: Result<PathBuf, PathsError>, tmp: &Path) -> PathBuf {
    r.unwrap_or_else(|e| {
        let dir = tmp.join("kabl");
        eprintln!("kabl: {e}; using {}", dir.display());
        log::error!("{e}; using {}", dir.display());
        dir
    })
}

/// In the new folder once the old one is copied; holds the old folder's path.
pub const MIGRATED: &str = ".migrated-from-appdata";

/// Files that store absolute paths (`patch_recents`, `folders`): copies have the old root
/// replaced by the new one.
const REBASED: [&str; 2] = ["library.json", "settings.toml"];

/// The copy from the folder used before, `(%APPDATA%\kabl, <Documents>\kabl)`: Windows only, and
/// only when neither `KABL_USER_DIR` nor `KABL_CONFIG_DIR` is set.
pub fn appdata_migration_in(
    os: Os,
    vars: Vars,
    documents: Option<&Path>,
) -> Option<(PathBuf, PathBuf)> {
    if os != Os::Windows
        || var(vars, "KABL_USER_DIR").is_some()
        || var(vars, "KABL_CONFIG_DIR").is_some()
    {
        return None;
    }
    Some((
        roaming(vars).ok()?.join("kabl"),
        user_dir_in(os, vars, documents).ok()?,
    ))
}

/// Copies the tree `old` into `new` once. Never changes `old` or overwrites a file in `new`;
/// each file is written under a name unique to the call and then linked or moved into place
/// without replacing anything, so several calls (threads or processes) may run at once. When
/// every file is copied, `MIGRATED` is written: later calls do nothing, so a file deleted from
/// `new` is not copied again. A missing `old` does nothing. An entry that is neither a file nor
/// a directory (a symlink or junction) is not followed: it is an error. On an error the rest is
/// still copied, the first error is returned and no marker is written.
pub fn migrate(old: &Path, new: &Path) -> io::Result<()> {
    let marker = new.join(MIGRATED);
    if marker.exists() || !old.is_dir() {
        return Ok(());
    }
    let mut first = None;
    copy_tree(old, new, (old, new), &mut |path, e| {
        log::warn!("copying {}: {e}", path.display());
        first.get_or_insert(e);
    });
    if let Some(e) = first {
        return Err(e);
    }
    std::fs::write(marker, old.to_string_lossy().as_bytes())?;
    log::info!("copied {} to {}", old.display(), new.display());
    Ok(())
}

type Fail<'a> = &'a mut dyn FnMut(&Path, io::Error);

fn copy_tree(from: &Path, to: &Path, roots: (&Path, &Path), fail: Fail) {
    if let Err(e) = std::fs::create_dir_all(to) {
        return fail(to, e);
    }
    let entries = match std::fs::read_dir(from) {
        Ok(d) => d,
        Err(e) => return fail(from, e),
    };
    for entry in entries {
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                fail(from, e);
                continue;
            }
        };
        let (src, dst) = (entry.path(), to.join(entry.file_name()));
        let r = entry.file_type().and_then(|kind| {
            if kind.is_dir() {
                copy_tree(&src, &dst, roots, fail);
            } else if !kind.is_file() {
                // Following links could leave the tree or loop; the user resolves these by hand.
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "not a file or directory (a link?), not copied",
                ));
            } else if !dst.exists() {
                let top = from == roots.0 && REBASED.iter().any(|f| *f == entry.file_name());
                copy_file(&src, &dst, top.then_some(roots))?;
            }
            Ok(())
        });
        if let Err(e) = r {
            fail(&src, e);
        }
    }
}

/// Copies `src` to `dst` unless `dst` exists, with `rebase` applied for `Some(roots)`.
fn copy_file(src: &Path, dst: &Path, roots: Option<(&Path, &Path)>) -> io::Result<()> {
    let mut bytes = std::fs::read(src)?;
    if let Some((old, new)) = roots {
        if let Ok(text) = std::str::from_utf8(&bytes) {
            bytes = rebase(text, old, new).into_bytes();
        }
    }
    // The pid and the counter make the name unique per call: a DAW may load kabl.clap and
    // kabl.vst3 into one process, each migrating at once.
    static CALLS: AtomicU64 = AtomicU64::new(0);
    let n = CALLS.fetch_add(1, Ordering::Relaxed);
    let name = dst.file_name().unwrap_or_default().to_string_lossy();
    let tmp = dst.with_file_name(format!(".{name}.{}-{n}.tmp", std::process::id()));
    match std::fs::write(&tmp, bytes) {
        Ok(()) => publish(&tmp, dst),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// Gives the complete file `tmp` the name `dst` unless `dst` exists, which is then kept; `tmp`
/// is removed either way. Public for the tests only.
#[doc(hidden)]
pub fn publish(tmp: &Path, dst: &Path) -> io::Result<()> {
    let r = match std::fs::hard_link(tmp, dst) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => move_new(tmp, dst),
        _ => Ok(()),
    };
    let _ = std::fs::remove_file(tmp);
    r
}

/// `path` as a NUL-terminated wide string in the `\\?\` form, which lifts the 260-character
/// limit of the Win32 file functions std does not wrap: `C:\a` becomes `\\?\C:\a` and
/// `\\server\share` becomes `\\?\UNC\server\share`. Verbatim paths are not normalised, so `/`
/// becomes `\`. Relative and already verbatim or device paths are kept. Public for the tests.
#[doc(hidden)]
pub fn verbatim_wide(path: &[u16]) -> Vec<u16> {
    let is = |c: u16, b: u8| c == u16::from(b);
    let sep = |c: u16| is(c, b'/') || is(c, b'\\');
    let (prefix, rest) = match path {
        [a, b, c, ..] if sep(*a) && sep(*b) && (is(*c, b'?') || is(*c, b'.')) => ("", path),
        [a, b, rest @ ..] if sep(*a) && sep(*b) => (r"\\?\UNC\", rest),
        [d, c, s, ..]
            if u8::try_from(*d).is_ok_and(|d| d.is_ascii_alphabetic())
                && is(*c, b':')
                && sep(*s) =>
        {
            (r"\\?\", path)
        }
        _ => ("", path),
    };
    let mut out: Vec<u16> = prefix.encode_utf16().collect();
    if prefix.is_empty() {
        out.extend_from_slice(rest);
    } else {
        out.extend(
            rest.iter()
                .map(|&c| if sep(c) { u16::from(b'\\') } else { c }),
        );
    }
    out.push(0);
    out
}

/// Moves `tmp` to `dst` where hard links are not supported (FAT or exFAT Documents), failing
/// rather than replacing: `std::fs::rename` replaces an existing `dst` on Windows. Public for
/// the tests only.
#[cfg(windows)]
#[doc(hidden)]
pub fn move_new(tmp: &Path, dst: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32;
    }
    let wide = |p: &Path| verbatim_wide(&p.as_os_str().encode_wide().collect::<Vec<_>>());
    let (from, to) = (wide(tmp), wide(dst));
    // SAFETY: both are NUL-terminated UTF-16 strings that outlive the call. Flags 0: no
    // MOVEFILE_REPLACE_EXISTING, so an existing `dst` fails the call and is left as it is.
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) } != 0 {
        return Ok(());
    }
    let e = io::Error::last_os_error();
    if e.kind() == io::ErrorKind::AlreadyExists {
        return Ok(());
    }
    Err(e)
}

/// Without hard links on Unix: `dst` is created only if absent, then filled. Not atomic (another
/// call may see `dst` half written), which is acceptable because the migration only runs on
/// Windows; this exists for `migrate` on other hosts and the tests. Public for the tests only.
#[cfg(not(windows))]
#[doc(hidden)]
pub fn move_new(tmp: &Path, dst: &Path) -> io::Result<()> {
    let mut from = std::fs::File::open(tmp)?;
    let mut out = match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dst)
    {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(()),
        r => r?,
    };
    io::copy(&mut from, &mut out).map(drop).inspect_err(|_| {
        let _ = std::fs::remove_file(dst);
    })
}

/// `text` with every path under `old` moved under `new`, spelled plain or with doubled
/// backslashes (JSON and TOML escapes).
pub fn rebase(text: &str, old: &Path, new: &Path) -> String {
    let (old, new) = (old.to_string_lossy(), new.to_string_lossy());
    let escaped = (old.replace('\\', "\\\\"), new.replace('\\', "\\\\"));
    let text = replace_root(text, &escaped.0, &escaped.1);
    if escaped.0 == old {
        return text;
    }
    replace_root(&text, &old, &new)
}

/// Replaces `old` where a separator or the end of a quoted string follows it.
fn replace_root(text: &str, old: &str, new: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(old) {
        let after = &rest[i + old.len()..];
        let whole = after.starts_with(['\\', '/', '"', '\'']);
        out.push_str(&rest[..i]);
        out.push_str(if whole { new } else { old });
        rest = after;
    }
    out.push_str(rest);
    out
}

fn real(key: &str) -> Option<OsString> {
    std::env::var_os(key)
}

/// The Documents folder from the Known Folder API, which follows redirection and OneDrive.
#[cfg(windows)]
fn known_documents() -> Option<PathBuf> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStringExt;
    #[repr(C)]
    struct Guid(u32, u16, u16, [u8; 8]);
    const FOLDERID_DOCUMENTS: Guid = Guid(
        0xFDD3_9AD0,
        0x238F,
        0x46AF,
        [0xAD, 0xB4, 0x6C, 0x85, 0x48, 0x03, 0x69, 0xC7],
    );
    #[link(name = "shell32")]
    extern "system" {
        fn SHGetKnownFolderPath(
            id: *const Guid,
            flags: u32,
            token: *mut c_void,
            path: *mut *mut u16,
        ) -> i32;
    }
    #[link(name = "ole32")]
    extern "system" {
        fn CoTaskMemFree(p: *mut c_void);
    }
    let mut out = std::ptr::null_mut();
    // SAFETY: the GUID and `out` outlive the call; a null token means the current user.
    let hr =
        unsafe { SHGetKnownFolderPath(&FOLDERID_DOCUMENTS, 0, std::ptr::null_mut(), &mut out) };
    let path = (hr >= 0 && !out.is_null()).then(|| {
        // SAFETY: on success `out` is a NUL-terminated UTF-16 string owned by us until freed.
        let wide = unsafe {
            let len = (0..).take_while(|&i| *out.add(i) != 0).count();
            std::slice::from_raw_parts(out, len)
        };
        PathBuf::from(OsString::from_wide(wide))
    });
    // SAFETY: the API's buffer is freed whether the call succeeded or not; null is allowed.
    unsafe { CoTaskMemFree(out.cast()) };
    path
}

#[cfg(not(windows))]
fn known_documents() -> Option<PathBuf> {
    None
}

fn documents() -> Option<&'static Path> {
    static DOCS: OnceLock<Option<PathBuf>> = OnceLock::new();
    DOCS.get_or_init(known_documents).as_deref()
}

/// Runs `migrate` once per process, before either folder is used. It never fails start-up.
fn migrate_once() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        if let Some((old, new)) = appdata_migration_in(HOST, &real, documents()) {
            if let Err(e) = migrate(&old, &new) {
                log::warn!(
                    "{} not fully copied, retried next start: {e}",
                    old.display()
                );
            }
        }
    });
}

pub fn user_dir() -> PathBuf {
    migrate_once();
    or_temp(user_dir_in(HOST, &real, documents()), &std::env::temp_dir())
}

pub fn config_dir() -> PathBuf {
    migrate_once();
    or_temp(
        config_dir_in(HOST, &real, documents()),
        &std::env::temp_dir(),
    )
}

pub fn log_dir() -> PathBuf {
    or_temp(log_dir_in(HOST, &real), &std::env::temp_dir())
}

/// A factory directory: `env_var`, else the first of [`factory_search_in`] that is a directory.
/// `dev` is the source checkout's copy (a development build). `canonical` resolves symlinks in
/// the result.
pub fn find_factory(env_var: &str, sub: &str, dev: PathBuf, canonical: bool) -> Option<PathBuf> {
    if let Some(d) = var(&real, env_var) {
        return Some(d);
    }
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|e| e.canonicalize().ok())
        .and_then(|e| e.parent().map(Path::to_path_buf));
    let candidates = factory_search_in(HOST, &real, exe_dir.as_deref(), sub, dev);
    candidates.into_iter().find(|d| d.is_dir()).map(|d| {
        if canonical {
            d.canonicalize().unwrap_or(d)
        } else {
            d
        }
    })
}
