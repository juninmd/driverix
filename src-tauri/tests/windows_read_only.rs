//! Runs the two read-only scripts on the machine that runs the tests, through the CLI. Nothing is
//! installed, searched online or changed. CI runs this on a Windows Server virtual machine.
#![cfg(windows)]

use driverix_lib::model::Device;
use std::io::Write;
use std::process::Command;

fn cli(args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_driverix-cli"))
        .args(args)
        .output()
        .expect("the CLI did not start");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{args:?} failed: {err}");
    String::from_utf8(out.stdout).expect("the output is not UTF-8")
}

/// Straight to stderr, so the CI log keeps what was read even when the test passes.
fn show(text: &str) {
    let _ = std::io::stderr().write_all(text.as_bytes());
}

#[test]
fn hardware_reads_this_machine() {
    let report = cli(&["hardware"]);
    show(&report);
    let sections: Vec<serde_json::Value> =
        serde_json::from_str(&cli(&["hardware", "--json"])).unwrap();
    let value = |id: &str, label: &str| {
        sections
            .iter()
            .find(|s| s["id"] == id)
            .and_then(|s| s["rows"].as_array())
            .and_then(|rows| rows.iter().find(|r| r["label"] == label))
            .map(|r| r["value"].as_str().unwrap_or_default().to_string())
            .unwrap_or_else(|| panic!("no {id} / {label} in {sections:#?}"))
    };
    assert!(value("os", "Sistema").contains("Windows"));
    assert_ne!(value("os", "Arquitetura"), "—");
    for s in &sections {
        assert_ne!(
            s["rows"].as_array().map(Vec::len),
            Some(0),
            "{} is empty",
            s["id"]
        );
    }
}

#[test]
fn devices_reads_this_machine() {
    let devices: Vec<Device> = serde_json::from_str(&cli(&["devices", "--json"])).unwrap();
    show(&format!("{} devices\n", devices.len()));
    assert!(devices.iter().all(|d| !d.instance_id.is_empty()));
    assert!(devices.iter().any(|d| !d.hardware_ids.is_empty()));
    let with_driver = devices
        .iter()
        .filter(|d| !d.inf.is_empty())
        .collect::<Vec<_>>();
    assert!(!with_driver.is_empty(), "no device reported its driver");
    assert!(with_driver
        .iter()
        .any(|d| d.date.is_some() && !d.version.is_empty()));
}
