//! The checks a factory composite's v2 shares when it only adds reset defaults to v1: the two
//! differ only there, a fresh card sits at its defaults, and v1 still loads and stays v1.
use kabl_core::{CompositeId, ModuleId, PatchState, PortRef};
use kabl_ui::{composites, PatchEditor};
use std::path::Path;

/// Module `id`'s param `name` as stored, or its default when unset.
pub fn stored(e: &PatchEditor, id: ModuleId, name: &str) -> f32 {
    let m = &e.state().modules[&id];
    let info = kabl_modules::registry::info_for(&m.kind).unwrap();
    let q = info.params.iter().find(|q| q.name == name).unwrap();
    m.params.get(name).copied().unwrap_or(q.default)
}

/// A module kind's own default for `param`.
pub fn own_default(kind: &str, param: &str) -> f32 {
    let info = kabl_modules::registry::info_for(kind).unwrap();
    info.params
        .iter()
        .find(|q| q.name == param)
        .unwrap()
        .default
}

/// `pkg` as JSON with the root's version set to 1 and every mapping's default removed.
pub fn without_defaults(mut pkg: composites::Package) -> serde_json::Value {
    let root = pkg.patch.composites.get_mut(&pkg.root).unwrap();
    root.definition.version = 1;
    for x in root.controls.values_mut() {
        if let Some(m) = &mut x.mapping {
            m.default = None;
        }
    }
    serde_json::to_value(&pkg).unwrap()
}

/// `pkg` inserted into an empty rack: each mapped control's default maps every target to the
/// value it is stored at, within `tol` (relative above 1). Returns (label, default) of the
/// mapped controls, in key order.
pub fn fresh_defaults(pkg: &composites::Package, tol: f32) -> Vec<(String, f32)> {
    let mut e = PatchEditor::seed_from(&PatchState::default());
    let id = composites::insert(&mut e, pkg).unwrap();
    let mut defaults = Vec::new();
    for x in e.state().composites[&id].controls.values() {
        let Some(m) = &x.mapping else { continue };
        let t = m
            .default
            .unwrap_or_else(|| panic!("{} has a default", x.label));
        defaults.push((x.label.clone(), t));
        for (target, scale) in x.targets().zip(&m.scales) {
            let PortRef::Param { id, param } = target else {
                panic!("{} targets a parameter", x.label);
            };
            let (want, got) = (scale.at(t), stored(&e, *id, param));
            assert!(
                (want - got).abs() <= tol * got.abs().max(1.0),
                "{}: {param} of #{id} is stored at {got}, its default is {want}",
                x.label
            );
        }
    }
    defaults
}

/// `bank`'s `<dir>/v1.json` decodes, and `v1` inserts into an empty rack at version 1 with no
/// reset defaults. Returns the editor and the card.
pub fn insert_v1(bank: &Path, dir: &str, v1: &composites::Package) -> (PatchEditor, CompositeId) {
    let bytes = std::fs::read(bank.join(dir).join("v1.json")).unwrap();
    composites::decode(&bytes).expect("v1 decodes");
    let mut e = PatchEditor::seed_from(&PatchState::default());
    let id = composites::insert(&mut e, v1).unwrap();
    let c = &e.state().composites[&id];
    assert_eq!(c.definition.version, 1);
    assert!(c
        .controls
        .values()
        .filter_map(|x| x.mapping.as_ref())
        .all(|m| m.default.is_none()));
    (e, id)
}

/// A save and a load keep the patch, card `id` still at v1.
pub fn stays_v1_through_save_and_load(e: &PatchEditor, id: CompositeId) {
    let song = tempfile::tempdir().unwrap();
    kabl_core::save(song.path(), e.log()).unwrap();
    let reopened = PatchEditor::from_log(kabl_core::load(song.path()).unwrap());
    assert_eq!(reopened.state(), e.state());
    assert_eq!(reopened.state().composites[&id].definition.version, 1);
}
