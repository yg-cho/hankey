//! Byte and rate labels shown on screen.

const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];

/// `1536` → `"1.5 KB"`. Powers of 1024, one decimal above bytes.
pub fn bytes(n: u64) -> String {
    if n < 1024 {
        return format!("{n} B");
    }
    let mut value = n as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// Bytes per second, `2048` → `"2.0 KB/s"`.
pub fn rate(n: u64) -> String {
    format!("{}/s", bytes(n))
}

/// `used` as a whole percentage of `total`, 0 when `total` is 0.
pub fn percent(used: u64, total: u64) -> u64 {
    if total == 0 {
        return 0;
    }
    (used as u128 * 100 / total as u128) as u64
}
