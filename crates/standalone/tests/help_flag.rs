//! `kabl --help` on the real binary: it prints the options and exits, and writes no file.
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// Runs `kabl` with every home and XDG folder in `home`. The two sink variables keep a build
/// that starts audio anyway off the default output, and it is stopped after 20 seconds.
fn kabl(args: &[&str], home: &std::path::Path) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_kabl"));
    command
        .args(args)
        .current_dir(home)
        .env("PIPEWIRE_NODE", "kabl_agents")
        .env("PULSE_SINK", "kabl_agents")
        .env_remove("KABL_USER_DIR")
        .env_remove("KABL_LOG_DIR")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for var in [
        "HOME",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_STATE_HOME",
        "XDG_CACHE_HOME",
    ] {
        command.env(var, home);
    }
    let mut child = command.spawn().unwrap();
    let start = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() > Duration::from_secs(20) {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("kabl {args:?} did not exit");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    child.wait_with_output().unwrap()
}

#[test]
fn help_prints_the_options_and_writes_no_file() {
    for args in [
        &["--help"][..],
        &["-h"],
        &["--patch", "--help"],
        &["--save-default", "-h"],
    ] {
        let home = tempfile::tempdir().unwrap();
        let o = kabl(args, home.path());
        assert_eq!(o.status.code(), Some(0), "{args:?}");
        let out = String::from_utf8(o.stdout).unwrap();
        assert!(out.starts_with("usage: kabl "), "{args:?}: {out}");
        assert!(out.contains("--patch"), "{args:?}: {out}");
        let left: Vec<_> = std::fs::read_dir(home.path()).unwrap().collect();
        assert!(left.is_empty(), "{args:?}: {left:?}");
    }
}
