//! The names the host reads for the sixteen slots through the exported `get_info`.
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
unsafe extern "C" fn extension(_: *const clap_host, id: *const c_char) -> *const c_void {
    if unsafe { CStr::from_ptr(id) } == CLAP_EXT_PARAMS {
        (&HOST_PARAMS as *const clap_host_params).cast()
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
        let mut lanes: [Lane; SLOTS] = Default::default();
        lanes[0].target = Some(targets[0].clone());
        lanes[2].target = Some(targets[1].clone());
        lanes[5].target = Some(targets[0].clone());

        // The worker may already have published auto-bound lanes; unbinding everything
        // must give back the plain names.
        shared.slot_names.sync(&Default::default());
        p.on_main_thread.unwrap()(plugin);
        RESCANS.store(0, Ordering::SeqCst);
        assert_eq!(names(plugin), fixed);
        assert!(!shared.slot_names.sync(&Default::default()));
        p.on_main_thread.unwrap()(plugin);
        assert_eq!(RESCANS.load(Ordering::SeqCst), 0);

        c.lanes = lanes.clone();
        assert!(shared.slot_names.sync(&lanes));
        p.on_main_thread.unwrap()(plugin);
        assert_eq!(RESCANS.swap(0, Ordering::SeqCst), CLAP_PARAM_RESCAN_INFO);
        let bound = names(plugin);
        let first = automation::slot_name(0, Some(&targets[0]));
        let target = first.strip_prefix("Slot 1: ").unwrap().to_owned();
        assert!(
            target.contains(&format!("#{}", targets[0].module)),
            "{first}"
        );
        assert_eq!(bound[0], first);
        assert_eq!(bound[1], "Slot 2");
        assert_eq!(bound[2], automation::slot_name(2, Some(&targets[1])));
        assert_eq!(bound[5], format!("Slot 6: {target}"));
        assert_ne!(bound[0][8..], bound[2][8..]);

        lanes[0].target = Some(targets[2].clone());
        c.lanes = lanes.clone();
        assert!(shared.slot_names.sync(&lanes));
        p.on_main_thread.unwrap()(plugin);
        assert_eq!(RESCANS.swap(0, Ordering::SeqCst), CLAP_PARAM_RESCAN_INFO);
        let rebound = names(plugin);
        assert_eq!(rebound[0], automation::slot_name(0, Some(&targets[2])));
        assert_ne!(rebound[0], bound[0]);
        assert_eq!(rebound[1..], bound[1..]);

        assert!(!shared.slot_names.sync(&lanes));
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
        param: "é".repeat(300),
    };
    let full = automation::slot_name(0, Some(&target));
    assert!(full.starts_with("Slot 1: Module #7 é"));
    unsafe {
        let plugin = create(&FACTORY, &host, descriptor().clap_id().as_ptr());
        assert!(!plugin.is_null());
        let p = &*plugin;
        assert!(p.init.unwrap()(plugin));
        let shared = &(*plugin.cast::<Outer>()).bridge.shared;
        shared.stop.store(true, Ordering::Release);
        let c = shared.control.lock().unwrap();
        let mut lanes: [Lane; SLOTS] = Default::default();
        lanes[0].target = Some(target);
        assert!(shared.slot_names.sync(&lanes));
        let cut = &names(plugin)[0];
        // 18 ASCII bytes, then two-byte characters: 255 bytes would split one.
        assert_eq!(cut.len(), 254);
        assert!(full.starts_with(cut.as_str()));
        drop(c);
        p.destroy.unwrap()(plugin);
    }
}
