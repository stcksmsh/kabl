//! Records the git commit for the About box (`about::version_line`). Outside a git checkout
//! (a source tarball) the commit is "unavailable".
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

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
    if let Err(e) = std::fs::rename(&tmp, &factory) {
        // An earlier or a concurrent build published the same content.
        assert!(factory.is_dir(), "publish the factory sounds: {e}");
        std::fs::remove_dir_all(&tmp).unwrap();
        // Fresh again for `prune`; not every platform opens a folder as a file.
        let _ = std::fs::File::open(&factory).and_then(|f| f.set_modified(SystemTime::now()));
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
    std::fs::rename(&tmp, out_dir.join("lessons.rs")).unwrap();
    println!("cargo:rerun-if-changed=../../lessons");
}

/// A name no other build running now, or one that died earlier, has used.
fn unique() -> String {
    let t = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    format!("{}-{}", std::process::id(), t.unwrap().as_nanos())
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
/// may still be reading it), and temporary folders a failed build left over an hour ago.
fn prune(out_dir: &Path, current: &Path) {
    const KEEP: usize = 4;
    let now = SystemTime::now();
    let mut trees = Vec::new();
    for e in std::fs::read_dir(out_dir).unwrap().flatten() {
        let (path, name) = (e.path(), e.file_name().to_string_lossy().into_owned());
        let used = e.metadata().and_then(|m| m.modified()).unwrap_or(now);
        let age = now.duration_since(used).unwrap_or_default();
        if name.starts_with("factory.tmp-") && age.as_secs() > 3600 {
            let _ = std::fs::remove_dir_all(&path);
        } else if name.starts_with("factory-") && path != current {
            trees.push((used, path));
        }
    }
    trees.sort();
    for (_, path) in trees.iter().rev().skip(KEEP - 1) {
        let _ = std::fs::remove_dir_all(path);
    }
}
