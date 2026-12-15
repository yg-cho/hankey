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
