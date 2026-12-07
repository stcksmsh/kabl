//! What the host reads for the slots through the exported `get_info`: IDs, names, hidden.
use super::*;
use crate::automation::{self, Lane, SLOTS};
use std::sync::atomic::{AtomicU32, Ordering};

static RESCANS: AtomicU32 = AtomicU32::new(0);
unsafe extern "C" fn rescan(_: *const clap_host, flags: u32) {
    RESCANS.fetch_or(flags, Ordering::SeqCst);
}
unsafe extern "C" fn clear(_: *const clap_host, _: u32, _: u32) {}
unsafe extern "C" fn ignore(_: *const clap_host) {}
static HOST_PARAMS: clap_host_params = clap_host_params {
    rescan: Some(rescan),
    clear: Some(clear),
    request_flush: Some(ignore),
};
static HIDE_RESCANS: AtomicU32 = AtomicU32::new(0);
unsafe extern "C" fn hide_rescan(_: *const clap_host, flags: u32) {
    HIDE_RESCANS.fetch_or(flags, Ordering::SeqCst);
}
/// For a test of its own: `RESCANS` belongs to the naming test, which runs in parallel.
static HIDE_HOST_PARAMS: clap_host_params = clap_host_params {
    rescan: Some(hide_rescan),
    clear: Some(clear),
    request_flush: Some(ignore),
};
/// The host's params extension: the one in `host_data` when set, else `HOST_PARAMS`.
unsafe extern "C" fn extension(host: *const clap_host, id: *const c_char) -> *const c_void {
    if unsafe { CStr::from_ptr(id) } == CLAP_EXT_PARAMS {
        let own = unsafe { (*host).host_data };
        if own.is_null() {
            (&HOST_PARAMS as *const clap_host_params).cast()
        } else {
            own.cast_const()
        }
    } else {
        ptr::null()
    }
}

fn host() -> clap_host {
    clap_host {
        clap_version: CLAP_VERSION,
        host_data: ptr::null_mut(),
        name: c"names host".as_ptr(),
        vendor: c"kabl".as_ptr(),
        url: c"".as_ptr(),
        version: c"1".as_ptr(),
        get_extension: Some(extension),
        request_restart: Some(ignore),
        request_process: Some(ignore),
        request_callback: Some(ignore),
    }
}

unsafe fn names(plugin: *const clap_plugin) -> Vec<String> {
    let p = unsafe { &*plugin };
    let params = unsafe {
        &*(p.get_extension.unwrap()(plugin, CLAP_EXT_PARAMS.as_ptr()).cast::<clap_plugin_params>())
    };
    (1..=SLOTS as u32)
        .map(|index| {
            let mut info: clap_param_info = unsafe { std::mem::zeroed() };
            assert!(unsafe { params.get_info.unwrap()(plugin, index, &mut info) });
            let name = unsafe { CStr::from_ptr(info.name.as_ptr()) };
            name.to_str().unwrap().to_owned()
        })
        .collect()
}

/// Unbound slots are `Slot 1`..`Slot 16` and the host is not asked to rescan. A bound slot is
/// named after its target, two slots bound to one target both show it, an unbound one stays
/// `Slot N`, and a rebind renames the slot and asks the host to rescan parameter info.
#[test]
fn bound_slots_are_named_after_their_targets_and_unbound_ones_slot_n() {
    let host = host();
    let fixed: Vec<String> = (1..=SLOTS).map(|i| format!("Slot {i}")).collect();
    unsafe {
        let plugin = create(&FACTORY, &host, descriptor().clap_id().as_ptr());
        assert!(!plugin.is_null());
        let p = &*plugin;
        assert!(p.init.unwrap()(plugin));
        let shared = &(*plugin.cast::<Outer>()).bridge.shared;
        shared.stop.store(true, Ordering::Release);
        // The control worker syncs its lanes under this lock; holding it while the lanes
        // change keeps its last sync from racing the assertions.
        let mut c = shared.control.lock().unwrap();
        let targets = automation::candidates(&c.patch);
        assert!(targets.len() >= 3);
        let mut lanes = automation::per_slot(|_| Lane::default());
        lanes[0].target = Some(targets[0].clone());
        lanes[2].target = Some(targets[1].clone());
        lanes[5].target = Some(targets[0].clone());

        // The worker may already have published auto-bound lanes; unbinding everything
        // must give back the plain names.
        shared.slot_names.sync(
            &c.patch,
            &automation::per_slot(|_| Lane::default()),
            &automation::per_slot(|_| None),
            automation::Mask::all(),
        );
        p.on_main_thread.unwrap()(plugin);
        RESCANS.store(0, Ordering::SeqCst);
        assert_eq!(names(plugin), fixed);
        assert!(!shared.slot_names.sync(
            &c.patch,
            &automation::per_slot(|_| Lane::default()),
            &automation::per_slot(|_| None),
            automation::Mask::all()
        ));
        p.on_main_thread.unwrap()(plugin);
        assert_eq!(RESCANS.load(Ordering::SeqCst), 0);

        c.lanes = lanes.clone();
        assert!(shared.slot_names.sync(
            &c.patch,
            &lanes,
            &automation::per_slot(|_| None),
            automation::Mask::default()
        ));
        p.on_main_thread.unwrap()(plugin);
        assert_eq!(RESCANS.swap(0, Ordering::SeqCst), CLAP_PARAM_RESCAN_INFO);
        let bound = names(plugin);
        let first = automation::slot_name(&c.patch, 0, Some(&targets[0]));
        let target = first.strip_prefix("Slot 1: ").unwrap().to_owned();
        // The module as the rack names it, never by id, and the slot keeps the parameter ID
        // of slot_ids_are_those_of_the_16_slot_builds_and_go_on_to_slot_1024.
        assert_eq!(first, "Slot 1: VA Oscillator Frequency");
        assert_eq!(info(plugin, 1).id, 1248030256);
        assert_eq!(bound[0], first);
        assert_eq!(bound[1], "Slot 2");
        assert_eq!(
            bound[2],
            automation::slot_name(&c.patch, 2, Some(&targets[1]))
        );
        assert_eq!(bound[5], format!("Slot 6: {target}"));
        assert_ne!(bound[0][8..], bound[2][8..]);

        lanes[0].target = Some(targets[2].clone());
        c.lanes = lanes.clone();
        assert!(shared.slot_names.sync(
            &c.patch,
            &lanes,
            &automation::per_slot(|_| None),
            automation::Mask::default()
        ));
        p.on_main_thread.unwrap()(plugin);
        assert_eq!(RESCANS.swap(0, Ordering::SeqCst), CLAP_PARAM_RESCAN_INFO);
        let rebound = names(plugin);
        assert_eq!(
            rebound[0],
            automation::slot_name(&c.patch, 0, Some(&targets[2]))
        );
        assert_ne!(rebound[0], bound[0]);
        assert_eq!(rebound[1..], bound[1..]);

        assert!(!shared.slot_names.sync(
            &c.patch,
            &lanes,
            &automation::per_slot(|_| None),
            automation::Mask::default()
        ));
        p.on_main_thread.unwrap()(plugin);
        assert_eq!(RESCANS.load(Ordering::SeqCst), 0);
        drop(c);
        p.destroy.unwrap()(plugin);
    }
}

/// CLAP's name buffer is 256 bytes: a longer name is cut, NUL-terminated, on a character
/// boundary.
#[test]
fn a_long_slot_name_is_cut_to_the_clap_buffer_on_a_character_boundary() {
    let host = host();
    let target = automation::Target {
        module: 7,
        kind: "nonexistent".into(),
        param: format!("x{}", "é".repeat(300)),
    };
    let patch = kabl_core::PatchState::default();
    let full = automation::slot_name(&patch, 0, Some(&target));
    assert!(full.starts_with("Slot 1: Module xé"));
    unsafe {
        let plugin = create(&FACTORY, &host, descriptor().clap_id().as_ptr());
        assert!(!plugin.is_null());
        let p = &*plugin;
        assert!(p.init.unwrap()(plugin));
        let shared = &(*plugin.cast::<Outer>()).bridge.shared;
        shared.stop.store(true, Ordering::Release);
        let c = shared.control.lock().unwrap();
        let mut lanes = automation::per_slot(|_| Lane::default());
        lanes[0].target = Some(target);
        assert!(shared.slot_names.sync(
            &patch,
            &lanes,
            &automation::per_slot(|_| None),
            automation::Mask::default()
        ));
        let cut = &names(plugin)[0];
        // 16 ASCII bytes, then two-byte characters: 255 bytes would split one.
        assert_eq!(cut.len(), 254);
        assert!(full.starts_with(cut.as_str()));
        drop(c);
        p.destroy.unwrap()(plugin);
    }
}

/// Rabin hash of nice-plug's `hash_param_id`, which the wrapper keeps to itself.
fn hash_param_id(id: &str) -> u32 {
    id.bytes()
        .fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b.into()))
        & !(1 << 31)
}

unsafe fn info(plugin: *const clap_plugin, index: u32) -> clap_param_info {
    let p = unsafe { &*plugin };
    let params = unsafe {
        &*(p.get_extension.unwrap()(plugin, CLAP_EXT_PARAMS.as_ptr()).cast::<clap_plugin_params>())
    };
    let mut info: clap_param_info = unsafe { std::mem::zeroed() };
    assert!(unsafe { params.get_info.unwrap()(plugin, index, &mut info) });
    info
}

/// Every slot keeps the ID of `slot_{n}`, so slots 1 to 16 are those of the 16-slot builds
/// and a saved project's automation still finds them; the host clock is last.
#[test]
fn slot_ids_are_those_of_the_16_slot_builds_and_go_on_to_slot_1024() {
    let host = host();
    unsafe {
        let plugin = create(&FACTORY, &host, descriptor().clap_id().as_ptr());
        assert!(!plugin.is_null());
        let p = &*plugin;
        assert!(p.init.unwrap()(plugin));
        let ids: Vec<u32> = (0..crate::PARAMS as u32)
            .map(|i| info(plugin, i).id)
            .collect();
        // Values of the 16-slot builds.
        assert_eq!(ids[0], 1322673149);
        assert_eq!(ids[1], 1248030256);
        assert_eq!(ids[16], 34232326);
        assert_eq!(ids[crate::HOST_CLOCK], 1371428535);
        for (slot, &id) in (1..=SLOTS).zip(&ids[1..]) {
            assert_eq!(id, hash_param_id(&format!("slot_{slot}")), "{slot}");
        }
        let unique: std::collections::HashSet<_> = ids.iter().collect();
        assert_eq!(unique.len(), crate::PARAMS);
        p.destroy.unwrap()(plugin);
    }
}

/// A slot with no target, or with one the "Exposed to DAW" setting leaves out, is hidden from
/// the host, and a change of either asks it to rescan parameter info.
#[test]
fn unused_and_unexposed_slots_are_hidden_and_the_host_rescans() {
    let mut host = host();
    host.host_data = (&HIDE_HOST_PARAMS as *const clap_host_params)
        .cast_mut()
        .cast();
    unsafe {
        let plugin = create(&FACTORY, &host, descriptor().clap_id().as_ptr());
        assert!(!plugin.is_null());
        let p = &*plugin;
        assert!(p.init.unwrap()(plugin));
        let shared = &(*plugin.cast::<Outer>()).bridge.shared;
        shared.stop.store(true, Ordering::Release);
        let mut c = shared.control.lock().unwrap();
        let hidden = |i: usize| info(plugin, i as u32 + 1).flags & CLAP_PARAM_IS_HIDDEN != 0;
        let advanced = automation::candidates(&c.patch)
            .into_iter()
            .find(|t| automation::category(&c.patch, t) == automation::Category::Advanced)
            .unwrap();
        let face = automation::candidates(&c.patch)
            .into_iter()
            .find(|t| automation::category(&c.patch, t) == automation::Category::Face)
            .unwrap();
        c.lanes = automation::per_slot(|_| Lane::default());
        c.lanes[0].target = Some(face);
        c.lanes[1].target = Some(advanced);
        c.expose = automation::Expose::default();
        let sync = |c: &crate::Control| shared.slot_names.sync_all(&c.patch, &c.lanes, &c.expose);
        // A sync from the worker before it stopped may still be pending.
        p.on_main_thread.unwrap()(plugin);
        sync(&c);
        HIDE_RESCANS.store(0, Ordering::SeqCst);
        p.on_main_thread.unwrap()(plugin);
        assert_eq!(
            HIDE_RESCANS.swap(0, Ordering::SeqCst),
            CLAP_PARAM_RESCAN_INFO
        );
        assert!(!hidden(0));
        assert!(hidden(1), "advanced is not exposed by default");
        assert!(hidden(2) && hidden(SLOTS - 1), "unused");
        let info0 = info(plugin, 1);
        assert_eq!(
            info0.flags & clap_sys::ext::params::CLAP_PARAM_IS_READONLY,
            0
        );

        c.set_exposed(automation::Category::Advanced, true);
        assert!(sync(&c));
        p.on_main_thread.unwrap()(plugin);
        assert_eq!(
            HIDE_RESCANS.swap(0, Ordering::SeqCst),
            CLAP_PARAM_RESCAN_INFO
        );
        assert!(!hidden(0) && !hidden(1));

        assert!(!sync(&c));
        p.on_main_thread.unwrap()(plugin);
        assert_eq!(HIDE_RESCANS.load(Ordering::SeqCst), 0);
        drop(c);
        p.destroy.unwrap()(plugin);
    }
}

static FIRST_RESCANS: AtomicU32 = AtomicU32::new(0);
unsafe extern "C" fn first_rescan(_: *const clap_host, flags: u32) {
    FIRST_RESCANS.fetch_or(flags, Ordering::SeqCst);
}
static FIRST_HOST_PARAMS: clap_host_params = clap_host_params {
    rescan: Some(first_rescan),
    clear: Some(clear),
    request_flush: Some(ignore),
};

/// The host may read parameter info right after init: the bound slots show and the rest are
/// hidden from the start, so the control worker's first pass changes nothing and asks for no
/// rescan. A host that fuzzes the visible params (clap-validator's param-set tests) must see
/// the same set in every fresh instance, however soon it asks.
#[test]
fn the_slots_are_named_and_hidden_from_the_first_get_info() {
    let mut host = host();
    host.host_data = (&FIRST_HOST_PARAMS as *const clap_host_params)
        .cast_mut()
        .cast();
    unsafe {
        let plugin = create(&FACTORY, &host, descriptor().clap_id().as_ptr());
        assert!(!plugin.is_null());
        let p = &*plugin;
        assert!(p.init.unwrap()(plugin));
        // The worker runs every 5 ms; give it several passes.
        std::thread::sleep(std::time::Duration::from_millis(100));
        p.on_main_thread.unwrap()(plugin);
        assert_eq!(FIRST_RESCANS.load(Ordering::SeqCst), 0);
        let seen: Vec<(String, bool)> = (1..=SLOTS as u32)
            .map(|index| {
                let info = info(plugin, index);
                let name = CStr::from_ptr(info.name.as_ptr()).to_str().unwrap();
                (name.to_owned(), info.flags & CLAP_PARAM_IS_HIDDEN != 0)
            })
            .collect();
        let shared = &(*plugin.cast::<Outer>()).bridge.shared;
        let c = shared.control.lock().unwrap();
        let hidden = automation::hidden(&c.patch, &c.lanes, &c.expose);
        assert!(
            (0..SLOTS).any(|i| !hidden.has(i)),
            "the default patch binds slots"
        );
        for (i, (name, flag)) in seen.into_iter().enumerate() {
            assert_eq!(flag, hidden.has(i), "slot {}", i + 1);
            assert_eq!(
                name,
                automation::slot_name(&c.patch, i, c.lanes[i].target.as_ref())
            );
        }
        drop(c);
        p.destroy.unwrap()(plugin);
    }
}

static LOAD_RESCANS: AtomicU32 = AtomicU32::new(0);
unsafe extern "C" fn load_rescan(_: *const clap_host, flags: u32) {
    LOAD_RESCANS.fetch_or(flags, Ordering::SeqCst);
}
static LOAD_HOST_PARAMS: clap_host_params = clap_host_params {
    rescan: Some(load_rescan),
    clear: Some(clear),
    request_flush: Some(ignore),
};
unsafe extern "C" fn read_bytes(stream: *const clap_istream, to: *mut c_void, size: u64) -> i64 {
    let (bytes, at) = unsafe { &mut *(*stream).ctx.cast::<(Vec<u8>, usize)>() };
    let n = (size as usize).min(bytes.len() - *at);
    unsafe { ptr::copy_nonoverlapping(bytes[*at..].as_ptr(), to.cast(), n) };
    *at += n;
    n as i64
}

/// A state load that changes the lanes tells the host their names in the same call (VST3
/// hosts through clap-wrapper keep the titles from that rescan), and the slots' names and
/// hidden flags are those of the loaded lanes.
#[test]
fn a_state_load_rescans_the_slot_names_at_once() {
    let mut host = host();
    host.host_data = (&LOAD_HOST_PARAMS as *const clap_host_params)
        .cast_mut()
        .cast();
    unsafe {
        let plugin = create(&FACTORY, &host, descriptor().clap_id().as_ptr());
        assert!(!plugin.is_null());
        let p = &*plugin;
        assert!(p.init.unwrap()(plugin));
        let shared = &(*plugin.cast::<Outer>()).bridge.shared;
        let mut state = shared.snapshot();
        let bound = (0..SLOTS)
            .find(|&i| state.lanes[i].target.is_some())
            .unwrap();
        state.lanes[bound] = Lane {
            target: None,
            retired: true,
        };
        let data = serde_json::to_vec(&state).unwrap();
        let mut bytes = (data.len() as u64).to_le_bytes().to_vec();
        bytes.extend(data);
        let mut source = (bytes, 0usize);
        let stream = clap_istream {
            ctx: (&mut source as *mut (Vec<u8>, usize)).cast(),
            read: Some(read_bytes),
        };
        LOAD_RESCANS.store(0, Ordering::SeqCst);
        assert!(load(plugin, &stream));
        assert_eq!(
            LOAD_RESCANS.load(Ordering::SeqCst),
            CLAP_PARAM_RESCAN_VALUES | CLAP_PARAM_RESCAN_INFO
        );
        let slot = info(plugin, bound as u32 + 1);
        let name = CStr::from_ptr(slot.name.as_ptr()).to_str().unwrap();
        assert_eq!(name, format!("Slot {}", bound + 1));
        assert_ne!(slot.flags & CLAP_PARAM_IS_HIDDEN, 0);
        p.destroy.unwrap()(plugin);
    }
}

static RENAME_RESCANS: AtomicU32 = AtomicU32::new(0);
unsafe extern "C" fn rename_rescan(_: *const clap_host, flags: u32) {
    RENAME_RESCANS.fetch_or(flags, Ordering::SeqCst);
}
static RENAME_HOST_PARAMS: clap_host_params = clap_host_params {
    rescan: Some(rename_rescan),
    clear: Some(clear),
    request_flush: Some(ignore),
};

/// "Rename for DAW…" names the control's slot `Slot N: <custom>` in `get_info` and asks the
/// host to rescan parameter info; an empty name gives the automatic one back.
#[test]
fn a_custom_name_names_the_slot_and_the_host_rescans() {
    let mut host = host();
    host.host_data = (&RENAME_HOST_PARAMS as *const clap_host_params)
        .cast_mut()
        .cast();
    unsafe {
        let plugin = create(&FACTORY, &host, descriptor().clap_id().as_ptr());
        assert!(!plugin.is_null());
        let p = &*plugin;
        assert!(p.init.unwrap()(plugin));
        let shared = &(*plugin.cast::<Outer>()).bridge.shared;
        shared.stop.store(true, Ordering::Release);
        let mut c = shared.control.lock().unwrap();
        let sync = |c: &crate::Control| shared.slot_names.sync_all(&c.patch, &c.lanes, &c.expose);
        // A sync from the worker before it stopped may still be pending.
        p.on_main_thread.unwrap()(plugin);
        sync(&c);
        p.on_main_thread.unwrap()(plugin);
        RENAME_RESCANS.store(0, Ordering::SeqCst);
        let slot = (0..SLOTS).find(|&i| c.lanes[i].target.is_some()).unwrap();
        let target = c.lanes[slot].target.clone().unwrap();
        let automatic = automation::slot_name(&c.patch, slot, Some(&target));
        assert_eq!(names(plugin)[slot], automatic);

        assert!(kabl_ui::daw_name::rename(
            &mut c.editor,
            target.module,
            &target.param,
            "Bass cut"
        ));
        assert!(c.pump());
        assert!(sync(&c));
        p.on_main_thread.unwrap()(plugin);
        assert_eq!(
            RENAME_RESCANS.swap(0, Ordering::SeqCst),
            CLAP_PARAM_RESCAN_INFO
        );
        assert_eq!(names(plugin)[slot], format!("Slot {}: Bass cut", slot + 1));

        assert!(kabl_ui::daw_name::rename(
            &mut c.editor,
            target.module,
            &target.param,
            ""
        ));
        assert!(c.pump());
        assert!(sync(&c));
        p.on_main_thread.unwrap()(plugin);
        assert_eq!(
            RENAME_RESCANS.swap(0, Ordering::SeqCst),
            CLAP_PARAM_RESCAN_INFO
        );
        assert_eq!(names(plugin)[slot], automatic);
        drop(c);
        p.destroy.unwrap()(plugin);
    }
}

/// The control worker syncs every pass: names are rebuilt only when a target or the rack
/// changes, and a second module of a kind renumbers the first where the host reads it.
#[test]
fn slot_names_rebuild_only_when_targets_or_the_rack_change() {
    let mut e = kabl_ui::PatchEditor::new();
    let osc = e.add_module("osc.va", kabl_core::Vec2 { x: 600.0, y: 0.0 });
    let target = automation::candidates(e.state())
        .into_iter()
        .find(|t| t.module == osc && t.param == "base_hz")
        .unwrap();
    let mut lanes = automation::per_slot(|_| Lane::default());
    lanes[0].target = Some(target);
    let expose = automation::Expose::default();
    let names = automation::SlotNames::default();
    assert!(names.sync_all(e.state(), &lanes, &expose));
    assert!(!names.sync_all(e.state(), &lanes, &expose));
    assert_eq!(names.name(0), "Slot 1: VA Oscillator Frequency");
    e.add_module("osc.va", kabl_core::Vec2 { x: 0.0, y: 0.0 });
    assert!(names.sync_all(e.state(), &lanes, &expose));
    assert_eq!(names.name(0), "Slot 1: VA Oscillator (2) Frequency");
    assert!(!names.sync_all(e.state(), &lanes, &expose));
}
