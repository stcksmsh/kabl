//! A piece that holds something of V2 (a Shape, a picture module, a wire at a picture socket) is
//! written as format 100; every other piece is written as before.

use std::path::Path;

use kabl_core::format::{load, read_kabl, save, write_kabl, FormatError};
use kabl_core::planes::needs_v2;
use kabl_core::{Op, PatchLog, PortRef, Source, Vec2};

fn add(id: u64, kind: &str) -> Op {
    Op::AddModule {
        id,
        kind: kind.into(),
        pos: Vec2::default(),
    }
}

fn wire(from: &str, to: &str) -> Op {
    let end = |id, port: &str| PortRef::Module {
        id,
        port: port.into(),
    };
    Op::Connect {
        id: 1,
        from: end(1, from),
        to: end(2, to),
    }
}

fn log_of(ops: impl IntoIterator<Item = Op>) -> PatchLog {
    let mut log = PatchLog::new();
    for (i, op) in ops.into_iter().enumerate() {
        log.append(op, i as u64 * 10_000, Source::User);
    }
    log
}

/// The number both file forms carry, after checking that both open again as the same piece.
fn number(log: &PatchLog) -> u32 {
    let dir = tempfile::tempdir().unwrap();
    save(dir.path(), log).unwrap();
    assert_eq!(load(dir.path()).unwrap().state(), log.state());
    let mut bytes = Vec::new();
    write_kabl(&mut bytes, log).unwrap();
    assert_eq!(read_kabl(&bytes[..]).unwrap().state(), log.state());
    let kabl = u16::from_le_bytes([bytes[14], bytes[15]]) as u32;
    let meta = std::fs::read_to_string(dir.path().join("meta.toml")).unwrap();
    assert_eq!(meta, format!("schema_version = {kabl}\n"));
    kabl
}

#[test]
fn a_piece_with_something_of_v2_is_written_as_100() {
    let osc = || add(1, "osc.va");
    for ops in [
        vec![osc(), add(2, "shape")],
        vec![osc(), add(2, "picture.any")],
        vec![Op::Group {
            ops: vec![
                osc(),
                Op::Group {
                    ops: vec![add(2, "shape")],
                },
            ],
        }],
        vec![osc(), add(2, "vca"), wire("picture.out", "in")],
        vec![osc(), add(2, "vca"), wire("out", "picture.in")],
    ] {
        assert_eq!(number(&log_of(ops.clone())), 100, "{ops:?}");
    }
}

/// The rule on a patch as it stands, which a plugin state and a box package go by.
#[test]
fn a_patch_with_a_picture_module_or_a_wire_at_a_picture_socket_needs_v2() {
    let needs = |kind: &str, from: &str, to: &str| {
        let log = log_of([add(1, "osc.va"), add(2, kind), wire(from, to)]);
        assert_eq!(log.state().cables.len(), 1);
        needs_v2(log.state())
    };
    assert!(!needs("vca", "out", "in"));
    assert!(needs("picture.any", "out", "in"));
    assert!(needs("vca", "picture.out", "in"));
    assert!(needs("vca", "out", "picture.in"));
    assert!(!needs("picture", "pictures", "picture"));
}

#[test]
fn a_plain_piece_is_written_as_before() {
    let log = log_of([add(1, "osc.va"), add(2, "vca"), wire("out", "in")]);
    assert_eq!(number(&log), 8);
    // Names that only look alike.
    let log = log_of([add(1, "shaper"), add(2, "picture"), wire("pictures", "in")]);
    assert_eq!(number(&log), 8);

    // Byte for byte: the pieces in the repository were written by builds without this rule.
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    for old in [
        "crates/core/tests/fixtures/mapping/schema10",
        "docs/composites/examples/voice",
    ] {
        let old = crates.parent().unwrap().join(old);
        let dir = tempfile::tempdir().unwrap();
        save(dir.path(), &load(&old).unwrap()).unwrap();
        for f in ["meta.toml", "log.jsonl"] {
            let read = |d: &Path| std::fs::read_to_string(d.join(f)).unwrap();
            assert!(read(dir.path()) == read(&old), "{old:?} {f}");
        }
    }
}

#[test]
fn a_removed_shape_keeps_100_because_the_history_holds_it() {
    let mut log = log_of([add(1, "osc.va"), add(2, "shape")]);
    log.append(Op::RemoveModule { id: 2 }, 90_000, Source::User);
    assert!(!needs_v2(log.state()));
    assert_eq!(number(&log), 100);
}

#[test]
fn a_shape_saved_as_8_opens_and_is_saved_as_100() {
    let log = log_of([add(1, "shape")]);
    let dir = tempfile::tempdir().unwrap();
    save(dir.path(), &log).unwrap();
    std::fs::write(dir.path().join("meta.toml"), "schema_version = 8\n").unwrap();
    let old = load(dir.path()).unwrap();
    assert_eq!(old.state(), log.state());
    assert_eq!(number(&old), 100);
}

#[test]
fn only_the_v1_numbers_and_100_open() {
    let log = log_of([add(1, "osc.va")]);
    let dir = tempfile::tempdir().unwrap();
    save(dir.path(), &log).unwrap();
    let mut bytes = Vec::new();
    write_kabl(&mut bytes, &log).unwrap();
    for n in 0..=300u16 {
        let toml = format!("schema_version = {n}\n");
        std::fs::write(dir.path().join("meta.toml"), toml).unwrap();
        bytes[14..16].copy_from_slice(&n.to_le_bytes());
        for read in [load(dir.path()), read_kabl(&bytes[..])] {
            match read {
                Ok(_) => assert!((8..=12).contains(&n) || n == 100, "{n} opened"),
                Err(FormatError::Unsupported(_)) => assert!(n < 8, "{n}"),
                Err(e @ FormatError::UnknownSchemaVersion(_)) => {
                    assert!(n > 12 && n != 100, "{n} refused");
                    assert!(format!("{e:?}").contains("made with a newer kabl"), "{e:?}");
                }
                Err(e) => panic!("{n}: {e:?}"),
            }
        }
    }
}
