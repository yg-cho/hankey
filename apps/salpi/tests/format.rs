use salpi::format::{bytes, percent, percent1, rate, ratio, si_bytes, si_rate, used_of};
use salpi::history::{LEN, Ring};

#[test]
fn bytes_below_one_kilobyte_stay_in_bytes() {
    assert_eq!(bytes(0), "0 B");
    assert_eq!(bytes(1023), "1023 B");
}

#[test]
fn bytes_scale_by_1024_with_one_decimal() {
    assert_eq!(bytes(1024), "1.0 KB");
    assert_eq!(bytes(1536), "1.5 KB");
    assert_eq!(bytes(5 * 1024 * 1024 + 512 * 1024), "5.5 MB");
    assert_eq!(bytes(16 * 1024 * 1024 * 1024), "16.0 GB");
    assert_eq!(bytes(3 * 1024u64.pow(4)), "3.0 TB");
}

#[test]
fn bytes_above_terabytes_stay_in_terabytes() {
    assert_eq!(bytes(2048 * 1024u64.pow(4)), "2048.0 TB");
}

#[test]
fn rate_appends_per_second() {
    assert_eq!(rate(0), "0 B/s");
    assert_eq!(rate(2048), "2.0 KB/s");
}

#[test]
fn percent_handles_zero_total_and_large_values() {
    assert_eq!(percent(50, 200), 25);
    assert_eq!(percent(1, 0), 0);
    assert_eq!(percent(u64::MAX, u64::MAX), 100);
}

#[test]
fn ring_keeps_insertion_order_before_full() {
    let mut ring = Ring::default();
    assert!(ring.is_empty());
    for v in [3, 1, 4] {
        ring.push(v);
    }
    assert_eq!(ring.len(), 3);
    assert_eq!(ring.iter().collect::<Vec<_>>(), vec![3, 1, 4]);
    assert_eq!(ring.iter().next_back(), Some(4));
}

#[test]
fn ring_caps_at_sixty_and_drops_oldest() {
    let mut ring = Ring::default();
    for v in 0..(LEN as u64 + 10) {
        ring.push(v);
    }
    assert_eq!(LEN, 60);
    assert_eq!(ring.len(), 60);
    let values: Vec<u64> = ring.iter().collect();
    assert_eq!(values.first(), Some(&10));
    assert_eq!(values.last(), Some(&69));
    assert_eq!(values, (10..70).collect::<Vec<_>>());
}

#[test]
fn ring_exactly_full_is_in_order() {
    let mut ring = Ring::default();
    for v in 0..LEN as u64 {
        ring.push(v);
    }
    assert_eq!(ring.iter().collect::<Vec<_>>(), (0..60).collect::<Vec<_>>());
}

#[test]
fn used_of_shares_the_total_unit() {
    let gb = 1024u64.pow(3);
    assert_eq!(used_of(250 * gb, 500 * gb), "250.0 / 500.0 GB");
    assert_eq!(used_of(512 * 1024 * 1024, 2 * gb), "0.5 / 2.0 GB");
    assert_eq!(used_of(0, 0), "0 / 0 B");
    assert_eq!(used_of(100, 1000), "100 / 1000 B");
}

#[test]
fn si_bytes_scale_by_1000_like_finder() {
    assert_eq!(si_bytes(999), "999 B");
    assert_eq!(si_bytes(1_000), "1.0 kB");
    assert_eq!(si_bytes(459_400_000_000), "459.4 GB");
    assert_eq!(si_bytes(494_384_795_648), "494.4 GB");
    assert_eq!(si_bytes(2_000_000_000_000), "2.0 TB");
}

#[test]
fn si_rate_uses_kilobytes_then_megabytes() {
    assert_eq!(si_rate(0), "0.0 kB/s");
    assert_eq!(si_rate(4_300), "4.3 kB/s");
    assert_eq!(si_rate(999_949), "999.9 kB/s");
    assert_eq!(si_rate(1_000_000), "1.0 MB/s");
    assert_eq!(si_rate(1_250_000), "1.2 MB/s");
}

#[test]
fn percent1_keeps_one_decimal() {
    assert_eq!(percent1(25.06), "25.1%");
    assert_eq!(percent1(0.0), "0.0%");
    assert_eq!(percent1(100.0), "100.0%");
}

#[test]
fn ratio_is_absent_for_an_empty_total() {
    assert_eq!(ratio(1, 4), Some(25.0));
    assert_eq!(ratio(1, 0), None);
}
