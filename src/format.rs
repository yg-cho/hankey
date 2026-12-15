const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];

fn unit_of(n: u64) -> usize {
    let mut unit = 0;
    let mut value = n;
    while value >= 1024 && unit < UNITS.len() - 1 {
        value /= 1024;
        unit += 1;
    }
    unit
}

fn scaled(n: u64, unit: usize) -> f64 {
    n as f64 / 1024f64.powi(unit as i32)
}

pub fn bytes(n: u64) -> String {
    match unit_of(n) {
        0 => format!("{n} B"),
        unit => format!("{:.1} {}", scaled(n, unit), UNITS[unit]),
    }
}

pub fn used_of(used: u64, total: u64) -> String {
    match unit_of(total) {
        0 => format!("{used} / {total} B"),
        unit => format!(
            "{:.1} / {:.1} {}",
            scaled(used, unit),
            scaled(total, unit),
            UNITS[unit]
        ),
    }
}

pub fn rate(n: u64) -> String {
    format!("{}/s", bytes(n))
}

pub fn percent(used: u64, total: u64) -> u64 {
    if total == 0 {
        return 0;
    }
    (used as u128 * 100 / total as u128) as u64
}

const SI_UNITS: [&str; 5] = ["B", "kB", "MB", "GB", "TB"];

/// Powers of 1000, as Finder shows storage.
pub fn si_bytes(n: u64) -> String {
    let mut unit = 0;
    let mut value = n as f64;
    while value >= 1000.0 && unit < SI_UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    match unit {
        0 => format!("{n} B"),
        _ => format!("{value:.1} {}", SI_UNITS[unit]),
    }
}

pub fn si_rate(n: u64) -> String {
    if n < 1_000_000 {
        format!("{:.1} kB/s", n as f64 / 1e3)
    } else {
        format!("{:.1} MB/s", n as f64 / 1e6)
    }
}

pub fn percent1(value: f64) -> String {
    format!("{value:.1}%")
}

pub fn ratio(used: u64, total: u64) -> Option<f64> {
    (total > 0).then(|| used as f64 * 100.0 / total as f64)
}
