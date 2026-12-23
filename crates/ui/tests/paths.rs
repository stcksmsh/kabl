//! Directory resolution on both platforms. The pure `*_in` functions take an environment map, so
//! the Windows rules are checked on Linux too.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use kabl_ui::library::paths::{
    appdata_migration_in, config_dir_in, factory_candidates_in, factory_search_in, log_dir_in,
    migrate, move_new, or_temp, publish, rebase, user_dir_in, verbatim_wide, Os, PathsError,
    MIGRATED,
};

fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
    let m: HashMap<String, OsString> = pairs
        .iter()
        .map(|(k, v)| (k.to_string(), OsString::from(v)))
        .collect();
    move |k| m.get(k).cloned()
}

fn p(s: &str) -> PathBuf {
    PathBuf::from(s)
}

struct Case {
    env: Vec<(&'static str, &'static str)>,
    user: &'static str,
    config: &'static str,
    log: &'static str,
}

fn case(
    env: &[(&'static str, &'static str)],
    user: &'static str,
    config: &'static str,
    log: &'static str,
) -> Case {
    Case {
        env: env.to_vec(),
        user,
        config,
        log,
    }
}

/// The values the hand-written XDG code produced before the paths module existed.
#[test]
fn unix_directories_match_the_old_resolution() {
    let table = [
        case(
            &[("HOME", "/h")],
            "/h/.local/share/kabl",
            "/h/.config/kabl",
            "/h/.local/state/kabl/logs",
        ),
        case(
            &[
                ("HOME", "/h"),
                ("XDG_DATA_HOME", "/d"),
                ("XDG_CONFIG_HOME", "/c"),
                ("XDG_STATE_HOME", "/s"),
            ],
            "/d/kabl",
            "/c/kabl",
            "/s/kabl/logs",
        ),
        case(
            &[
                ("HOME", "/h"),
                ("KABL_USER_DIR", "/u"),
                ("KABL_CONFIG_DIR", "/k"),
            ],
            "/u",
            "/k",
            "/u/logs",
        ),
        case(
            &[
                ("HOME", "/h"),
                ("KABL_USER_DIR", "/u"),
                ("KABL_LOG_DIR", "/l"),
            ],
            "/u",
            "/h/.config/kabl",
            "/l",
        ),
        // Empty counts as unset.
        case(
            &[
                ("HOME", "/h"),
                ("XDG_DATA_HOME", ""),
                ("XDG_CONFIG_HOME", ""),
                ("XDG_STATE_HOME", ""),
                ("KABL_CONFIG_DIR", ""),
            ],
            "/h/.local/share/kabl",
            "/h/.config/kabl",
            "/h/.local/state/kabl/logs",
        ),
        // Empty override counts as unset (it was an empty path before).
        case(
            &[("HOME", "/h"), ("KABL_USER_DIR", "")],
            "/h/.local/share/kabl",
            "/h/.config/kabl",
            "/h/.local/state/kabl/logs",
        ),
        // No HOME: the current directory, as before.
        case(
            &[],
            "./.local/share/kabl",
            "./.config/kabl",
            "./.local/state/kabl/logs",
        ),
    ];
    for c in &table {
        let e = env(&c.env);
        let docs = Some(Path::new("/docs"));
        assert_eq!(
            user_dir_in(Os::Unix, &e, docs),
            Ok(p(c.user)),
            "{:?}",
            c.env
        );
        assert_eq!(
            config_dir_in(Os::Unix, &e, docs),
            Ok(p(c.config)),
            "{:?}",
            c.env
        );
        assert_eq!(appdata_migration_in(Os::Unix, &e, docs), None);
        assert_eq!(log_dir_in(Os::Unix, &e), Ok(p(c.log)), "{:?}", c.env);
    }
}

#[test]
fn unix_factory_candidates_match_the_old_search_order() {
    let exe = Path::new("/opt/kabl/bin");
    let e = env(&[]);
    assert_eq!(
        factory_candidates_in(Os::Unix, &e, Some(exe), "patches"),
        [
            p("/opt/kabl/bin/../share/kabl/patches"),
            p("/usr/local/share/kabl/patches"),
            p("/usr/share/kabl/patches"),
        ]
    );
    let e = env(&[("XDG_DATA_DIRS", "/a:/b")]);
    assert_eq!(
        factory_candidates_in(Os::Unix, &e, None, "factory-composites"),
        [
            p("/a/kabl/factory-composites"),
            p("/b/kabl/factory-composites")
        ]
    );
    let e = env(&[("XDG_DATA_DIRS", "")]);
    assert_eq!(
        factory_candidates_in(Os::Unix, &e, None, "patches"),
        [
            p("/usr/local/share/kabl/patches"),
            p("/usr/share/kabl/patches")
        ]
    );
}

#[test]
fn a_plugin_finds_the_home_install() {
    // The host's folder, not kabl's.
    let daw = Some(Path::new("/opt/daw/bin"));
    for sub in ["patches", "factory-composites"] {
        for (pairs, want) in [
            (("HOME", "/h"), "/h/.local/share/kabl"),
            (("XDG_DATA_HOME", "/d"), "/d/kabl"),
        ] {
            let e = env(&[pairs]);
            let got = factory_search_in(Os::Unix, &e, daw, sub, p("/src"));
            assert_eq!(got.last(), Some(&p(want).join(sub)), "{pairs:?}");
        }
        // install.sh ignores XDG_DATA_HOME, so both are searched; the same folder once.
        for (xdg, want) in [
            ("/d", &["/d", "/h/.local/share"][..]),
            ("/h/.local/share", &["/h/.local/share"][..]),
        ] {
            let e = env(&[("HOME", "/h"), ("XDG_DATA_HOME", xdg)]);
            let got = factory_search_in(Os::Unix, &e, None, sub, p("/src"));
            let after_dev: Vec<_> = got.into_iter().skip_while(|d| d != &p("/src")).collect();
            let mut expected = vec![p("/src")];
            expected.extend(want.iter().map(|d| p(d).join("kabl").join(sub)));
            assert_eq!(after_dev, expected, "{xdg}");
        }
    }
}

#[test]
fn a_plugin_finds_the_program_files_install() {
    let pf = Path::new(r"C:\Program Files");
    for key in ["ProgramW6432", "ProgramFiles"] {
        let e = env(&[(key, r"C:\Program Files")]);
        for sub in ["patches", "factory-composites"] {
            let want = pf.join("kabl").join("share").join("kabl").join(sub);
            for exe in [None, Some(Path::new(r"C:\Daw"))] {
                let got = factory_search_in(Os::Windows, &e, exe, sub, p("src"));
                assert_eq!(got.last(), Some(&want), "{key} {exe:?}");
            }
        }
    }
    // A 32-bit host's ProgramFiles is the x86 folder; kabl is installed in the 64-bit one.
    let e = env(&[("ProgramW6432", "64"), ("ProgramFiles", "86")]);
    assert_eq!(
        factory_search_in(Os::Windows, &e, None, "patches", p("src")),
        [p("src"), p("64").join("kabl/share/kabl/patches")]
    );
}

#[test]
fn the_checkout_wins_over_the_install() {
    let e = env(&[("XDG_DATA_DIRS", "/sys"), ("HOME", "/h")]);
    assert_eq!(
        factory_search_in(
            Os::Unix,
            &e,
            Some(Path::new("/x/bin")),
            "patches",
            p("/src")
        ),
        [
            p("/x/bin/../share/kabl/patches"),
            p("/sys/kabl/patches"),
            p("/src"),
            p("/h/.local/share/kabl/patches"),
        ]
    );
    let e = env(&[("ProgramFiles", "pf")]);
    assert_eq!(
        factory_search_in(Os::Windows, &e, Some(Path::new("x")), "patches", p("src")),
        [
            p("x").join("share/kabl/patches"),
            p("src"),
            p("pf").join("kabl/share/kabl/patches"),
        ]
    );
    // Unset and empty variables add nothing.
    let empty = [
        ("HOME", ""),
        ("XDG_DATA_HOME", ""),
        ("ProgramW6432", ""),
        ("ProgramFiles", ""),
    ];
    for e in [env(&[]), env(&empty)] {
        assert_eq!(
            factory_search_in(Os::Windows, &e, None, "patches", p("src")),
            [p("src")]
        );
        assert_eq!(
            factory_search_in(Os::Unix, &e, None, "patches", p("/src")).last(),
            Some(&p("/src"))
        );
    }
}

#[test]
fn windows_directories_use_documents_and_localappdata() {
    let e = env(&[
        ("APPDATA", r"C:\Users\Ana\AppData\Roaming"),
        ("LOCALAPPDATA", r"C:\Users\Ana\AppData\Local"),
        ("USERPROFILE", r"C:\Users\Ana"),
        // Linux variables mean nothing there.
        ("XDG_DATA_HOME", "/d"),
        ("HOME", "/h"),
    ]);
    // OneDrive's Known Folder Move: the API's answer, not USERPROFILE, wins.
    let docs = Path::new(r"C:\Users\Ana\OneDrive\Documents");
    let kabl = docs.join("kabl");
    assert_eq!(user_dir_in(Os::Windows, &e, Some(docs)), Ok(kabl.clone()));
    assert_eq!(config_dir_in(Os::Windows, &e, Some(docs)), Ok(kabl.clone()));
    assert_eq!(
        log_dir_in(Os::Windows, &e),
        Ok(Path::new(r"C:\Users\Ana\AppData\Local")
            .join("kabl")
            .join("logs"))
    );
    assert_eq!(
        appdata_migration_in(Os::Windows, &e, Some(docs)),
        Some((
            Path::new(r"C:\Users\Ana\AppData\Roaming").join("kabl"),
            kabl
        ))
    );
    assert_eq!(
        factory_candidates_in(Os::Windows, &e, Some(Path::new(r"C:\Kabl")), "patches"),
        [Path::new(r"C:\Kabl")
            .join("share")
            .join("kabl")
            .join("patches")]
    );
}

#[test]
fn windows_falls_back_to_userprofile_then_errors() {
    let e = env(&[("USERPROFILE", r"C:\Users\Ana"), ("APPDATA", "")]);
    let home = Path::new(r"C:\Users\Ana");
    let base = home.join("AppData");
    let docs = home.join("Documents").join("kabl");
    assert_eq!(user_dir_in(Os::Windows, &e, None), Ok(docs.clone()));
    assert_eq!(config_dir_in(Os::Windows, &e, None), Ok(docs.clone()));
    assert_eq!(
        log_dir_in(Os::Windows, &e),
        Ok(base.join("Local").join("kabl").join("logs"))
    );
    assert_eq!(
        appdata_migration_in(Os::Windows, &e, None),
        Some((base.join("Roaming").join("kabl"), docs.clone()))
    );
    let none = env(&[]);
    assert_eq!(
        user_dir_in(Os::Windows, &none, None),
        Err(PathsError("Documents"))
    );
    assert_eq!(
        config_dir_in(Os::Windows, &none, None),
        Err(PathsError("Documents"))
    );
    assert_eq!(
        log_dir_in(Os::Windows, &none),
        Err(PathsError("%LOCALAPPDATA%"))
    );
    assert_eq!(appdata_migration_in(Os::Windows, &none, None), None);
    assert!(PathsError("Documents").to_string().contains("Documents"));
    // The plain functions use <tmp>/kabl, never the current directory.
    let tmp = Path::new("/t");
    assert_eq!(
        or_temp(user_dir_in(Os::Windows, &none, None), tmp),
        tmp.join("kabl")
    );
    assert_eq!(or_temp(user_dir_in(Os::Windows, &e, None), tmp), docs);
}

#[test]
fn overrides_win_on_windows_too() {
    let e = env(&[
        ("KABL_USER_DIR", r"D:\u"),
        ("KABL_CONFIG_DIR", r"D:\c"),
        ("KABL_LOG_DIR", r"D:\l"),
    ]);
    let docs = Some(Path::new(r"C:\Docs"));
    assert_eq!(user_dir_in(Os::Windows, &e, docs), Ok(p(r"D:\u")));
    assert_eq!(config_dir_in(Os::Windows, &e, docs), Ok(p(r"D:\c")));
    assert_eq!(log_dir_in(Os::Windows, &e), Ok(p(r"D:\l")));
    assert_eq!(appdata_migration_in(Os::Windows, &e, docs), None);
    // Either override alone stops the copy.
    for key in ["KABL_USER_DIR", "KABL_CONFIG_DIR"] {
        let e = env(&[(key, r"D:\u"), ("APPDATA", r"C:\r")]);
        assert_eq!(appdata_migration_in(Os::Windows, &e, docs), None, "{key}");
    }
    // No APPDATA needed once an override is set.
    let e = env(&[("KABL_USER_DIR", r"D:\u")]);
    assert_eq!(
        log_dir_in(Os::Windows, &e),
        Ok(Path::new(r"D:\u").join("logs"))
    );
}

/// The real-environment wrappers and the factory override, in one test because the
/// environment is process-wide.
#[cfg(unix)]
#[test]
fn real_environment_wrappers() {
    use kabl_ui::library::paths;
    let d = tempfile::tempdir().unwrap();
    let r = d.path();
    std::env::set_var("KABL_USER_DIR", r.join("u"));
    std::env::set_var("KABL_CONFIG_DIR", r.join("c"));
    std::env::remove_var("KABL_LOG_DIR");
    std::env::set_var("KABL_FACTORY_COMPOSITES_DIR", r.join("fc"));
    assert_eq!(paths::user_dir(), r.join("u"));
    assert_eq!(paths::config_dir(), r.join("c"));
    assert_eq!(paths::log_dir(), r.join("u").join("logs"));
    assert_eq!(kabl_ui::composites::find_factory_bank(), Some(r.join("fc")));
    // Empty factory overrides count as unset: the search continues instead of returning "".
    std::env::set_var("KABL_FACTORY_DIR", "");
    std::env::set_var("KABL_FACTORY_COMPOSITES_DIR", "");
    for var in ["KABL_FACTORY_DIR", "KABL_FACTORY_COMPOSITES_DIR"] {
        assert_eq!(
            paths::find_factory(var, "no-such-sub", r.to_path_buf(), false),
            Some(r.to_path_buf())
        );
    }
    // With the variable unset an install location is searched, which is all a plugin has. The
    // sub folder exists nowhere else, so an installed kabl or the checkout cannot answer.
    let sub = "paths-test-install-only";
    let installed = r.join("data").join("kabl").join(sub);
    std::fs::create_dir_all(&installed).unwrap();
    std::env::set_var("XDG_DATA_HOME", r.join("data"));
    std::env::remove_var("KABL_FACTORY_DIR");
    assert_eq!(
        paths::find_factory("KABL_FACTORY_DIR", sub, r.join("no-such-dev"), false),
        Some(installed)
    );
}

#[test]
fn home_comes_from_userprofile_on_windows_and_home_on_unix() {
    use kabl_ui::library::paths::home_dir_in;
    let e = env(&[("HOME", "/home/x"), ("USERPROFILE", "C:\\Users\\x")]);
    assert_eq!(home_dir_in(Os::Unix, &e), Some(p("/home/x")));
    assert_eq!(home_dir_in(Os::Windows, &e), Some(p("C:\\Users\\x")));
    let only_home = env(&[("HOME", "/home/x"), ("USERPROFILE", "")]);
    assert_eq!(home_dir_in(Os::Windows, &only_home), None);
    assert_eq!(home_dir_in(Os::Unix, &env(&[])), None);
}

/// Every file under `root` by relative path, with its bytes.
fn tree(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        for e in std::fs::read_dir(dir).unwrap().map(Result::unwrap) {
            let path = e.path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let rel = path.strip_prefix(root).unwrap().to_path_buf();
                out.push((rel, std::fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort();
    out
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn migration_copies_once_and_never_overwrites() {
    let d = tempfile::tempdir().unwrap();
    let (old, new) = (
        d.path().join("Roaming/kabl"),
        d.path().join("Documents/kabl"),
    );
    write(&old.join("sounds/a.kabl"), "a");
    write(&old.join("sounds/deep/b.kabl"), "b");
    write(&old.join("themes/t.toml"), "old theme");
    write(&old.join("modules/m/1.kablmod"), "m");
    write(&new.join("themes/t.toml"), "new theme");
    let before = tree(&old);

    migrate(&old, &new).unwrap();
    assert_eq!(tree(&old), before, "the old folder is never changed");
    let copied = tree(&new);
    let names: Vec<_> = copied.iter().map(|(p, _)| p.clone()).collect();
    assert_eq!(
        names,
        [
            p(MIGRATED),
            p("modules/m/1.kablmod"),
            p("sounds/a.kabl"),
            p("sounds/deep/b.kabl"),
            p("themes/t.toml"),
        ]
    );
    assert_eq!(
        std::fs::read_to_string(new.join("themes/t.toml")).unwrap(),
        "new theme"
    );
    assert_eq!(
        std::fs::read_to_string(new.join(MIGRATED)).unwrap(),
        old.to_string_lossy()
    );

    // The marker makes it a no-op: a sound deleted later stays deleted.
    std::fs::remove_file(new.join("sounds/a.kabl")).unwrap();
    write(&old.join("sounds/c.kabl"), "c");
    migrate(&old, &new).unwrap();
    assert!(!new.join("sounds/a.kabl").exists());
    assert!(!new.join("sounds/c.kabl").exists());
}

#[test]
fn migration_without_an_old_folder_does_nothing() {
    let d = tempfile::tempdir().unwrap();
    let new = d.path().join("Documents/kabl");
    migrate(&d.path().join("missing"), &new).unwrap();
    assert!(!new.exists());
}

#[test]
fn a_failed_migration_writes_no_marker_and_copies_the_rest() {
    let d = tempfile::tempdir().unwrap();
    let (old, new) = (d.path().join("old"), d.path().join("new"));
    write(&old.join("sounds/x.kabl"), "x");
    write(&old.join("themes/t.toml"), "t");
    // A file where the folder `sounds` should go: that part cannot be copied.
    write(&new.join("sounds"), "in the way");
    assert!(migrate(&old, &new).is_err());
    assert!(!new.join(MIGRATED).exists());
    assert_eq!(
        std::fs::read_to_string(new.join("themes/t.toml")).unwrap(),
        "t"
    );
    // Fixed, the next start finishes it.
    std::fs::remove_file(new.join("sounds")).unwrap();
    migrate(&old, &new).unwrap();
    assert!(new.join("sounds/x.kabl").exists());
    assert!(new.join(MIGRATED).exists());
}

#[test]
fn migration_moves_stored_paths_to_the_new_folder() {
    let d = tempfile::tempdir().unwrap();
    let (old, new) = (d.path().join("old/kabl"), d.path().join("new/kabl"));
    let (o, n) = (old.display(), new.display());
    write(
        &old.join("library.json"),
        &format!(r#"{{"patch_recents":["{o}/sounds/a.kabl","{o}-x/b.kabl","/elsewhere/c.kabl"]}}"#),
    );
    write(
        &old.join("settings.toml"),
        &format!("[folders]\npatches = \"{o}\"\n"),
    );
    write(&old.join("sounds/library.json"), &format!("\"{o}/x\""));
    migrate(&old, &new).unwrap();
    assert_eq!(
        std::fs::read_to_string(new.join("library.json")).unwrap(),
        format!(r#"{{"patch_recents":["{n}/sounds/a.kabl","{o}-x/b.kabl","/elsewhere/c.kabl"]}}"#)
    );
    assert_eq!(
        std::fs::read_to_string(new.join("settings.toml")).unwrap(),
        format!("[folders]\npatches = \"{n}\"\n")
    );
    // Only the two preference files at the top.
    assert_eq!(
        std::fs::read_to_string(new.join("sounds/library.json")).unwrap(),
        format!("\"{o}/x\"")
    );
}

/// JSON and TOML basic strings double the backslashes; TOML literal strings keep them.
#[test]
fn rebase_handles_windows_spellings() {
    let old = Path::new(r"C:\Users\Ana\AppData\Roaming\kabl");
    let new = Path::new(r"C:\Users\Ana\OneDrive\Documents\kabl");
    let json = r#"["C:\\Users\\Ana\\AppData\\Roaming\\kabl\\sounds\\a.kabl","C:\\Users\\Ana\\AppData\\Roaming\\kabl2\\b.kabl"]"#;
    let toml_text = r#"patches = 'C:\Users\Ana\AppData\Roaming\kabl\sounds'
art = "C:\\Users\\Ana\\AppData\\Roaming\\kabl"
"#;
    assert_eq!(
        rebase(json, old, new),
        r#"["C:\\Users\\Ana\\OneDrive\\Documents\\kabl\\sounds\\a.kabl","C:\\Users\\Ana\\AppData\\Roaming\\kabl2\\b.kabl"]"#
    );
    assert_eq!(
        rebase(toml_text, old, new),
        r#"patches = 'C:\Users\Ana\OneDrive\Documents\kabl\sounds'
art = "C:\\Users\\Ana\\OneDrive\\Documents\\kabl"
"#
    );
}

/// A DAW loading kabl.clap and kabl.vst3 runs two migrations in one process at once.
#[test]
fn concurrent_migrations_in_one_process_copy_every_file_whole() {
    for round in 0..4 {
        let d = tempfile::tempdir().unwrap();
        let (old, new) = (d.path().join("old"), d.path().join("new"));
        for i in 0..100 {
            let body = format!("{round}-{i};").repeat(8 * 1024 + i);
            write(&old.join(format!("sounds/{i}.kabl")), &body);
        }
        std::thread::scope(|s| {
            let runs: Vec<_> = (0..2).map(|_| s.spawn(|| migrate(&old, &new))).collect();
            for r in runs {
                r.join().unwrap().unwrap();
            }
        });
        let mut copied = tree(&new);
        copied.retain(|(p, _)| p != Path::new(MIGRATED));
        assert_eq!(copied, tree(&old), "round {round}");
        assert!(new.join(MIGRATED).exists());
    }
}

/// Links are not followed: the run is an error, so the marker waits until the user fixes it.
#[cfg(unix)]
#[test]
fn a_link_in_the_old_folder_is_an_error_and_writes_no_marker() {
    let d = tempfile::tempdir().unwrap();
    let (old, new) = (d.path().join("old"), d.path().join("new"));
    write(&old.join("sounds/a.kabl"), "a");
    write(&d.path().join("elsewhere/b.kabl"), "b");
    std::os::unix::fs::symlink(d.path().join("elsewhere/b.kabl"), old.join("sounds/b.kabl"))
        .unwrap();
    std::os::unix::fs::symlink(d.path().join("elsewhere"), old.join("linked")).unwrap();
    assert!(migrate(&old, &new).is_err());
    assert!(!new.join(MIGRATED).exists());
    assert_eq!(
        std::fs::read_to_string(new.join("sounds/a.kabl")).unwrap(),
        "a"
    );
    std::fs::remove_file(old.join("sounds/b.kabl")).unwrap();
    std::fs::remove_file(old.join("linked")).unwrap();
    migrate(&old, &new).unwrap();
    assert!(new.join(MIGRATED).exists());
}

/// A file that appears in the new folder between the check and the publish is kept.
#[test]
fn publishing_keeps_an_existing_destination_and_removes_the_temp() {
    let d = tempfile::tempdir().unwrap();
    let (tmp, dst) = (d.path().join(".a.tmp"), d.path().join("a"));
    write(&tmp, "copy");
    write(&dst, "theirs");
    publish(&tmp, &dst).unwrap();
    assert_eq!(std::fs::read_to_string(&dst).unwrap(), "theirs");
    assert!(!tmp.exists());

    std::fs::remove_file(&dst).unwrap();
    write(&tmp, "copy");
    publish(&tmp, &dst).unwrap();
    assert_eq!(std::fs::read_to_string(&dst).unwrap(), "copy");
    assert!(!tmp.exists());
}

/// The fallback where hard links fail never replaces either.
#[test]
fn the_move_fallback_keeps_an_existing_destination() {
    let d = tempfile::tempdir().unwrap();
    let (tmp, dst) = (d.path().join(".a.tmp"), d.path().join("a"));
    write(&tmp, "copy");
    write(&dst, "theirs");
    move_new(&tmp, &dst).unwrap();
    assert_eq!(std::fs::read_to_string(&dst).unwrap(), "theirs");

    std::fs::remove_file(&dst).unwrap();
    move_new(&tmp, &dst).unwrap();
    assert_eq!(std::fs::read_to_string(&dst).unwrap(), "copy");
}

#[test]
fn long_windows_paths_get_the_verbatim_prefix() {
    let v = |s: &str| String::from_utf16(&verbatim_wide(&s.encode_utf16().collect::<Vec<_>>()));
    let cases = [
        (
            r"C:\Users\Ana\Documents\kabl\a",
            r"\\?\C:\Users\Ana\Documents\kabl\a",
        ),
        ("d:/Docs/kabl/a", r"\\?\d:\Docs\kabl\a"),
        (r"\\server\share\kabl\a", r"\\?\UNC\server\share\kabl\a"),
        (r"\\?\C:\already", r"\\?\C:\already"),
        (r"\\.\pipe\x", r"\\.\pipe\x"),
        (r"relative\a", r"relative\a"),
        (r"C:relative", r"C:relative"),
        ("", ""),
    ];
    for (input, want) in cases {
        assert_eq!(v(input).unwrap(), format!("{want}\0"), "{input}");
    }
}
