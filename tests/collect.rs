use std::time::Duration;

use salpi::collect::{
    Pressure, RunState, Sampler, Snapshot, is_counted_interface, is_shown_disk, per_second,
};

#[test]
fn per_second_divides_by_elapsed_time() {
    assert_eq!(per_second(1000, Duration::from_millis(500)), 2000);
    assert_eq!(per_second(3000, Duration::from_secs(2)), 1500);
    assert_eq!(per_second(1000, Duration::ZERO), 0);
}

#[test]
fn pressure_levels_map_to_three_steps() {
    assert_eq!(Pressure::from_level(1), Pressure::Normal);
    assert_eq!(Pressure::from_level(2), Pressure::Warn);
    assert_eq!(Pressure::from_level(4), Pressure::Critical);
    assert_eq!(Pressure::from_level(0), Pressure::Unknown);
    assert_eq!(Pressure::from_level(3), Pressure::Unknown);
}

#[test]
fn kernel_status_codes_map_to_run_states() {
    assert_eq!(RunState::from_kernel(2), RunState::Run);
    assert_eq!(RunState::from_kernel(4), RunState::Stop);
    assert_eq!(RunState::from_kernel(5), RunState::Zombie);
    assert_eq!(RunState::from_kernel(99), RunState::Unknown);
}

#[test]
fn only_root_and_external_volumes_are_shown() {
    assert!(is_shown_disk("/"));
    assert!(is_shown_disk("/Volumes/USB"));
    assert!(!is_shown_disk("/System/Volumes/Data"));
    assert!(!is_shown_disk("/System/Volumes/VM"));
    assert!(!is_shown_disk("/dev"));
}

#[test]
fn only_en_interfaces_are_counted() {
    assert!(is_counted_interface("en0"));
    assert!(is_counted_interface("en5"));
    assert!(!is_counted_interface("lo0"));
    assert!(!is_counted_interface("utun3"));
    assert!(!is_counted_interface("awdl0"));
    assert!(!is_counted_interface("bridge0"));
}

#[test]
fn sample_includes_own_process_with_details() {
    let mut sampler = Sampler::new().expect("sampler");
    let mut snap = Snapshot::default();
    sampler.sample(&mut snap);

    let me = std::process::id();
    let own = snap.procs.iter().find(|p| p.pid == me).expect("own pid in snapshot");
    let detail = own.detail.as_ref().expect("own process is readable");
    assert!(!detail.user.is_empty());
    assert!(detail.start_time > 0);
    assert!(detail.mem > 0);
    assert_eq!(detail.parent, Some(std::os::unix::process::parent_id()));
    assert_eq!(detail.state, RunState::Run);
}

#[test]
fn sample_fills_summary_values() {
    let mut sampler = Sampler::new().expect("sampler");
    let mut snap = Snapshot::default();
    sampler.sample(&mut snap);

    assert!(!snap.cpu.cores.is_empty());
    assert!(snap.mem.total > 0 && snap.mem.used <= snap.mem.total);
    assert_ne!(snap.mem.pressure, Pressure::Unknown);
    let root = snap.disks.first().expect("root disk listed first");
    assert_eq!(root.mount, "/");
    assert!(root.total > 0 && root.available <= root.total);
    assert!(snap.disks.iter().all(|d| !d.mount.starts_with("/System/Volumes")));
    assert!(snap.procs.windows(2).all(|w| w[0].pid < w[1].pid));
}

#[test]
fn other_users_processes_carry_no_detail() {
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    let mut sampler = Sampler::new().expect("sampler");
    let mut snap = Snapshot::default();
    sampler.sample(&mut snap);

    let launchd = snap.procs.iter().find(|p| p.pid == 1).expect("launchd listed");
    assert!(!launchd.name.is_empty());
    assert_eq!(launchd.detail, None);
}
