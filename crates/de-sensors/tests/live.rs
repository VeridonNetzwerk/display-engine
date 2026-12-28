// SPDX-License-Identifier: GPL-3.0-or-later
//! Reads real values from this PC. Only checks what exists on every Windows PC.

#![cfg(windows)]

use de_sensors::{Hub, Unit, unit_of};
use std::time::Duration;

#[test]
fn reads_basic_values_and_skips_unknown_ids() {
    let mut hub = Hub::new();
    let ids = [
        "cpu.load",
        "mem.total",
        "mem.load",
        "uptime",
        "disk.C.total",
        "gibt.es.nicht",
    ];
    let first = hub.read(&ids);
    assert!(first["mem.total"] > 0.0);
    assert!(first["uptime"] > 0.0);
    assert!(first["disk.C.total"] > 0.0);
    assert!(!first.contains_key("gibt.es.nicht"));
    std::thread::sleep(Duration::from_millis(300));
    let second = hub.read(&ids);
    let load = second["cpu.load"];
    assert!((0.0..=100.0).contains(&load), "CPU-Last {load}");
    assert!((0.0..=100.0).contains(&second["mem.load"]));
}

#[test]
fn reads_only_what_is_asked() {
    let mut hub = Hub::new();
    let r = hub.read(&["mem.used"]);
    assert!(r.keys().all(|k| k.starts_with("mem.")), "{r:?}");
}

#[test]
fn list_contains_cores_and_units_match() {
    let mut hub = Hub::new();
    let list = hub.list();
    assert!(list.iter().any(|s| s.id == "cpu.core.0.load"));
    for s in &list {
        assert_eq!(unit_of(&s.id), Some(s.unit), "{}", s.id);
    }
    assert!(
        list.iter()
            .any(|s| s.id == "mem.total" && s.unit == Unit::Bytes)
    );
}
