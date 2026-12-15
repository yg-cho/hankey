use salpi::readings::{BatteryRegistry, CpuSplit, CpuTicks, LinkKind, MemSplit, PowerSource};

fn ticks(user: u32, system: u32, idle: u32, nice: u32) -> CpuTicks {
    CpuTicks {
        user,
        system,
        idle,
        nice,
    }
}

#[test]
fn cpu_split_is_the_share_of_each_tick_delta() {
    let split = CpuSplit::between(ticks(100, 50, 1000, 0), ticks(160, 70, 1100, 20)).unwrap();
    assert_eq!(split.user, 40.0);
    assert_eq!(split.system, 10.0);
    assert_eq!(split.idle, 50.0);
    assert_eq!(split.busy(), 50.0);
}

#[test]
fn cpu_split_is_absent_when_no_tick_passed() {
    let t = ticks(5, 5, 5, 5);
    assert_eq!(CpuSplit::between(t, t), None);
}

#[test]
fn cpu_split_survives_counter_wrap() {
    let split = CpuSplit::between(ticks(u32::MAX, 0, 0, 0), ticks(9, 0, 10, 0)).unwrap();
    assert_eq!(split.user, 50.0);
    assert_eq!(split.idle, 50.0);
}

#[test]
fn pressure_percent_is_wired_plus_compressed_over_total() {
    let split = MemSplit {
        app: 3,
        wired: 6,
        compressed: 5,
    };
    assert_eq!(split.pressure_percent(16), Some(68.75));
    assert_eq!(split.pressure_percent(0), None);
}

fn this_mac() -> BatteryRegistry {
    BatteryRegistry {
        current_capacity: Some(59),
        max_capacity: Some(100),
        design_capacity: Some(4629),
        nominal_capacity: Some(4727),
        cycle_count: Some(57),
        temperature: None,
        external_connected: Some(false),
        is_charging: Some(false),
    }
}

#[test]
fn battery_reads_this_macs_registry_like_system_information() {
    let b = this_mac().battery();
    assert_eq!(b.charge, Some(59.0));
    assert_eq!(b.source, Some(PowerSource::Battery));
    assert_eq!(b.health, Some(100.0));
    assert_eq!(b.cycles, Some(57));
    assert_eq!(b.celsius, None);
}

#[test]
fn battery_facts_are_absent_rather_than_zero() {
    let b = BatteryRegistry {
        max_capacity: Some(0),
        design_capacity: Some(0),
        temperature: Some(0),
        external_connected: None,
        cycle_count: Some(-1),
        ..this_mac()
    }
    .battery();
    assert_eq!(b.charge, None);
    assert_eq!(b.health, None);
    assert_eq!(b.celsius, None);
    assert_eq!(b.source, None);
    assert_eq!(b.cycles, None);
    assert_eq!(BatteryRegistry::default().battery().charge, None);
}

#[test]
fn battery_on_adapter_reports_charging_and_temperature() {
    let b = BatteryRegistry {
        external_connected: Some(true),
        is_charging: Some(true),
        temperature: Some(3012),
        nominal_capacity: Some(4166),
        ..this_mac()
    }
    .battery();
    assert_eq!(b.source, Some(PowerSource::Adapter { charging: true }));
    assert_eq!(b.celsius, Some(30.12));
    assert_eq!(b.health.map(|h| (h * 10.0).round() / 10.0), Some(90.0));
}

#[test]
fn link_kind_follows_the_interface_functional_type() {
    assert_eq!(LinkKind::from_functional_type(3), LinkKind::WiFi);
    assert_eq!(LinkKind::from_functional_type(2), LinkKind::Ethernet);
    assert_eq!(LinkKind::from_functional_type(0), LinkKind::Other);
    assert_eq!(LinkKind::from_functional_type(4), LinkKind::Other);
}
