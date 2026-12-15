use std::time::Duration;

use salpi::collect::{
    Cadence, Pressure, RunState, Sampler, Snapshot, is_counted_interface, is_shown_disk, per_second,
};

const TERMINAL: Cadence = Cadence {
    process_list_every: 2,
    volume_list_every: 10,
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
    let mut sampler = Sampler::new(TERMINAL).expect("sampler");
    let mut snap = Snapshot::default();
    sampler.sample(&mut snap);

    let me = std::process::id();
    let own = snap
        .procs
        .iter()
        .find(|p| p.pid == me)
        .expect("own pid in snapshot");
    let detail = own.readable.as_ref().expect("own process is readable");
    assert!(!detail.user.is_empty());
    assert!(detail.start_time > 0);
    assert!(detail.mem > 0);
    assert_eq!(detail.parent, Some(std::os::unix::process::parent_id()));
    assert_eq!(detail.state, RunState::Run);
}

/// Activity Monitor's number: written memory counts, file pages that are only
/// read do not, however much of them is resident.
#[test]
fn process_memory_is_physical_footprint() {
    const MB: usize = 1 << 20;
    let own_mem = |sampler: &mut Sampler, snap: &mut Snapshot| {
        sampler.refresh_processes(snap);
        let me = std::process::id();
        snap.procs
            .iter()
            .find(|p| p.pid == me)
            .and_then(|p| p.readable.as_ref())
            .expect("own detail")
            .mem
    };
    let touch = |ptr: *const u8, len: usize| {
        let sum = (0..len)
            .step_by(4096)
            .map(|i| unsafe { ptr.add(i).read_volatile() } as u64)
            .sum::<u64>();
        std::hint::black_box(sum);
    };
    let mut sampler = Sampler::new(TERMINAL).expect("sampler");
    let mut snap = Snapshot::default();

    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("footprint-file");
    std::fs::write(&path, vec![1u8; 128 * MB]).expect("write file");
    let file = std::fs::File::open(&path).expect("open file");
    let before = own_mem(&mut sampler, &mut snap);
    let mapped = unsafe {
        use std::os::fd::AsRawFd;
        libc::mmap(
            std::ptr::null_mut(),
            128 * MB,
            libc::PROT_READ,
            libc::MAP_PRIVATE,
            file.as_raw_fd(),
            0,
        )
    };
    assert_ne!(mapped, libc::MAP_FAILED);
    touch(mapped as *const u8, 128 * MB);
    let after_file = own_mem(&mut sampler, &mut snap);
    unsafe { libc::munmap(mapped, 128 * MB) };
    let _ = std::fs::remove_file(&path);
    assert!(
        after_file < before + 32 * MB as u64,
        "128 MB of read-only file pages added {} MB",
        after_file.saturating_sub(before) / MB as u64
    );

    let written = vec![7u8; 64 * MB];
    touch(written.as_ptr(), written.len());
    let after_write = own_mem(&mut sampler, &mut snap);
    assert!(
        after_write >= after_file + 48 * MB as u64,
        "64 MB of written memory added {} MB",
        after_write.saturating_sub(after_file) / MB as u64
    );
    drop(written);
}

#[test]
fn sample_fills_summary_values() {
    let mut sampler = Sampler::new(TERMINAL).expect("sampler");
    let mut snap = Snapshot::default();
    sampler.sample(&mut snap);

    assert!(!snap.cpu.cores.is_empty());
    assert!(snap.mem.total > 0 && snap.mem.used <= snap.mem.total);
    assert_ne!(snap.mem.pressure, Pressure::Unknown);
    let root = snap.disks.first().expect("root disk listed first");
    assert_eq!(root.mount, "/");
    assert!(root.total > 0 && root.available <= root.total);
    assert!(
        snap.disks
            .iter()
            .all(|d| !d.mount.starts_with("/System/Volumes"))
    );
}

#[test]
fn disk_write_rate_updates_on_every_sample() {
    let mut sampler = Sampler::new(TERMINAL).expect("sampler");
    let mut snap = Snapshot::default();
    sampler.sample(&mut snap);
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("disk-rate-file");
    for i in 1..=11 {
        let mut file = std::fs::File::create(&path).expect("create file");
        std::io::Write::write_all(&mut file, &vec![i as u8; 1 << 20]).expect("write file");
        file.sync_all().expect("sync file");
        std::thread::sleep(std::time::Duration::from_millis(20));
        sampler.sample(&mut snap);
        let write = snap.disk_io.write;
        assert!(
            write > 0,
            "sample {i}: no write rate after a synced 1 MB write"
        );
        assert!(
            write < 100_000_000_000,
            "sample {i}: {write} B/s is a lifetime total, not a rate"
        );
    }
    let _ = std::fs::remove_file(&path);
    assert_eq!(snap.disks.first().map(|d| d.mount.as_str()), Some("/"));
}

#[test]
fn other_users_processes_carry_no_detail() {
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    let mut sampler = Sampler::new(TERMINAL).expect("sampler");
    let mut snap = Snapshot::default();
    sampler.sample(&mut snap);

    let launchd = snap
        .procs
        .iter()
        .find(|p| p.pid == 1)
        .expect("launchd listed");
    assert!(!launchd.name.is_empty());
    assert_eq!(launchd.readable, None);
}

#[test]
fn process_list_refreshes_at_the_callers_cadence() {
    let mut sampler = Sampler::new(Cadence {
        process_list_every: 3,
        volume_list_every: 100,
    })
    .expect("sampler");
    let mut snap = Snapshot::default();
    let refreshed: Vec<bool> = (0..7)
        .map(|_| {
            snap.procs.clear();
            sampler.sample(&mut snap);
            !snap.procs.is_empty()
        })
        .collect();
    assert_eq!(refreshed, [true, false, false, true, false, false, true]);
}

#[test]
fn cpu_mem_sample_leaves_lists_and_rates_alone() {
    let mut sampler = Sampler::new(TERMINAL).expect("sampler");
    let mut snap = Snapshot::default();
    sampler.sample_cpu_mem(&mut snap);

    assert!(!snap.cpu.cores.is_empty());
    assert!(snap.mem.total > 0 && snap.mem.used <= snap.mem.total);
    assert_ne!(snap.mem.pressure, Pressure::Unknown);
    assert!(snap.procs.is_empty());
    assert!(snap.disks.is_empty());
}
