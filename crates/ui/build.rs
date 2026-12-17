//! Records the git commit for the About box (`about::version_line`). Outside a git checkout
//! (a source tarball) the commit is "unavailable".
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

fn main() {
    // Windows icon for kabl-ui.exe (Explorer, taskbar, Start menu); a no-op on other targets.
    embed_resource::compile("assets/windows/kabl.rc", embed_resource::NONE)
        .manifest_optional()
        .unwrap();
    println!("cargo:rerun-if-changed=assets/windows");
    let out = std::process::Command::new("git")
        .args(["rev-parse", "--short=12", "HEAD"])
        .output();
    if let Some(o) = out.ok().filter(|o| o.status.success()) {
        let dirty = std::process::Command::new("git")
            .args(["status", "--porcelain", "--untracked-files=no"])
            .output()
            .is_ok_and(|s| !s.stdout.is_empty());
        let rev = String::from_utf8_lossy(&o.stdout).trim().to_string();
        println!(
            "cargo:rustc-env=KABL_COMMIT={rev}{}",
            if dirty { "+modified" } else { "" }
        );
    }
    println!("cargo:rerun-if-changed=../../.git/HEAD");
    println!("cargo:rerun-if-changed=../../.git/index");

    // The factory sounds are folders in git; the app reads only `.kabl` files. Pack them (with
    // the code behind `kabl pack-tree`) so a development build and the tests find them. Another
    // build of this crate may share OUT_DIR (two checkouts, one target dir) while a test reads
    // the tree, so pack into a fresh folder and publish it whole by a rename, named by its
    // content: a reader never sees a missing or half-written tree.
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let tmp = out_dir.join(format!("factory.tmp-{}", unique()));
    std::fs::create_dir(&tmp).unwrap();
    let src = Path::new("../../patches");
    if src.is_dir() {
        kabl_core::format::pack_tree(src, &tmp).expect("pack the factory sounds");
    }
    let mut hash = std::hash::DefaultHasher::new();
    hash_tree(&tmp, &tmp, &mut hash);
    let factory = out_dir.join(format!("factory-{:016x}", hash.finish()));
    // Marks the tree used now, for `prune`, before it is published or reused, so a concurrent
    // prune that reads the stamp after this keeps it. A file beside the tree, as Windows opens no
    // folder as one.
    std::fs::File::create(stamp(&factory))
        .and_then(|f| f.set_modified(SystemTime::now()))
        .unwrap();
    if let Err(e) = rename(&tmp, &factory) {
        // An earlier or a concurrent build published the same content.
        assert!(factory.is_dir(), "publish the factory sounds: {e}");
        std::fs::remove_dir_all(&tmp).unwrap();
    }
    prune(&out_dir, &factory);
    println!("cargo:rustc-env=KABL_FACTORY_BUILD={}", factory.display());
    println!("cargo:rerun-if-changed=../../patches");

    // Every `lessons/*.toml`, embedded by name in file-name order (`lessons::all`). Parsed at run
    // time; a bad file fails `lessons::tests`, not the build.
    let mut files: Vec<_> = std::fs::read_dir("../../lessons")
        .expect("the lessons/ folder")
        .map(|e| e.unwrap().path().canonicalize().unwrap())
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .collect();
    files.sort();
    let list: String = files
        .iter()
        .map(|p| {
            format!(
                "({:?}, include_str!({:?})),\n",
                p.file_name().unwrap().to_string_lossy(),
                p.display().to_string()
            )
        })
        .collect();
    // Written beside and renamed over, so a build reading it never sees half a file.
    let tmp = out_dir.join(format!("lessons.rs.tmp-{}", unique()));
    std::fs::write(&tmp, format!("&[\n{list}]")).unwrap();
    rename(&tmp, &out_dir.join("lessons.rs")).unwrap();
    println!("cargo:rerun-if-changed=../../lessons");

    // Every `locales/*.json`, embedded by language code (`i18n`). Weblate names files like
    // `pt_BR.json`; the code is `pt-BR`. Read at run time; a bad file fails the i18n tests.
    let mut files: Vec<_> = std::fs::read_dir("../../locales")
        .expect("the locales/ folder")
        .map(|e| e.unwrap().path().canonicalize().unwrap())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    let list: String = files
        .iter()
        .map(|p| {
            println!("cargo:rerun-if-changed={}", p.display());
            let code = p.file_stem().unwrap().to_string_lossy().replace('_', "-");
            format!("({code:?}, include_str!({:?})),\n", p.display().to_string())
        })
        .collect();
    let tmp = out_dir.join(format!("locales.rs.tmp-{}", unique()));
    std::fs::write(&tmp, format!("&[\n{list}]")).unwrap();
    rename(&tmp, &out_dir.join("locales.rs")).unwrap();
    println!("cargo:rerun-if-changed=../../locales");
}

/// A name no other build running now, or one that died earlier, has used.
fn unique() -> String {
    let t = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    format!("{}-{}", std::process::id(), t.unwrap().as_nanos())
}

/// Renames `from` to `to`, trying again a few times while Windows refuses it for a moment (a
/// virus scanner or the indexer still holding a file just written). A folder already at `to`
/// is a refusal that lasts, so it is returned at once.
fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    for _ in 0..5 {
        match std::fs::rename(from, to) {
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied && !to.is_dir() => {
                std::thread::sleep(Duration::from_millis(100));
            }
            result => return result,
        }
    }
    std::fs::rename(from, to)
}

/// The file whose modified time says when a build last used the factory tree at `tree`.
fn stamp(tree: &Path) -> PathBuf {
    tree.with_extension("used")
}

/// Hashes the files under `dir`, their paths from `base` and their bytes, in name order.
fn hash_tree(dir: &Path, base: &Path, h: &mut impl Hasher) {
    let mut paths: Vec<_> = (std::fs::read_dir(dir).unwrap())
        .map(|e| e.unwrap().path())
        .collect();
    paths.sort();
    for p in paths {
        p.strip_prefix(base).unwrap().hash(h);
        if p.is_dir() {
            hash_tree(&p, base, h);
        } else {
            std::fs::read(&p).unwrap().hash(h);
        }
    }
}

/// Removes all but the few most recently used factory trees (a test built against an older one
/// may still be reading it) with their stamps, and temporary files and stamps without a tree that
/// a killed build left over an hour ago.
fn prune(out_dir: &Path, current: &Path) {
    const KEEP: usize = 4;
    let now = SystemTime::now();
    let modified = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified());
    let mut trees = Vec::new();
    for e in std::fs::read_dir(out_dir).unwrap().flatten() {
        let (path, name) = (e.path(), e.file_name().to_string_lossy().into_owned());
        let age = now
            .duration_since(modified(&path).unwrap_or(now))
            .unwrap_or_default();
        if name.starts_with("factory.tmp-") && age.as_secs() > 3600 {
            let _ = std::fs::remove_dir_all(&path);
        } else if name.starts_with("lessons.rs.tmp-") && age.as_secs() > 3600 {
            let _ = std::fs::remove_file(&path);
        } else if name.starts_with("factory-") && name.ends_with(".used") {
            if age.as_secs() > 3600 && !path.with_extension("").exists() {
                let _ = std::fs::remove_file(&path);
            }
        } else if name.starts_with("factory-") && path != current {
            // A tree whose stamp is missing counts as used when it was last written.
            let used = modified(&stamp(&path)).or_else(|_| modified(&path));
            trees.push((used.unwrap_or(now), path));
        }
    }
    trees.sort();
    for (i, (_, path)) in trees.iter().rev().skip(KEEP - 1).enumerate() {
        // Moved aside first, so a removal that stops partway (a killed build, a file Windows holds
        // open) leaves a temporary folder, never a damaged tree under a name a later build reuses.
        // A tree that cannot be moved is left whole.
        let doomed = out_dir.join(format!("factory.tmp-{}-{i}", unique()));
        if std::fs::rename(path, &doomed).is_ok() {
            let _ = std::fs::remove_dir_all(&doomed);
            let _ = std::fs::remove_file(stamp(path));
        }
    }
}
