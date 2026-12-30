//! Helpers to drive the real window on a virtual display.

#![allow(dead_code)]

pub mod server;

use std::time::{Duration, Instant};

use gtk::glib;

/// Run the main loop until `done`, or panic after ten seconds.
pub fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "timed out: {what}"
        );
        pump(5);
    }
}

pub fn pump(milliseconds: u64) {
    let context = glib::MainContext::default();
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(milliseconds) {
        while context.iteration(false) {}
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// A file like the ones of GE-Proton, with this folder inside.
pub fn proton_archive(id: &str) -> Vec<u8> {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join(id);
    std::fs::create_dir_all(folder.join("files")).unwrap();
    std::fs::write(folder.join("proton"), "#!/bin/sh\n").unwrap();
    std::fs::write(folder.join("files/library"), vec![7; 200_000]).unwrap();
    let text = format!(
        "\"compatibilitytools\"\n{{\n\"compat_tools\"\n{{\n\"{id}\" // Name\n{{\n\"display_name\" \"{id}\"\n\"from_oslist\" \"windows\"\n}}\n}}\n}}\n"
    );
    std::fs::write(folder.join("compatibilitytool.vdf"), text).unwrap();
    archive(root.path(), id)
}

pub fn archive(root: &std::path::Path, name: &str) -> Vec<u8> {
    let output = std::process::Command::new("tar")
        .args(["--create", "--gzip", "--directory"])
        .arg(root)
        .arg(name)
        .output()
        .unwrap();
    assert!(output.status.success());
    output.stdout
}

/// What GitHub says about a version whose file is this.
pub fn proton_release(address: &str, tag: &str, title: &str, file: &[u8]) -> serde_json::Value {
    let sum = gtk::glib::compute_checksum_for_data(gtk::glib::ChecksumType::Sha256, file).unwrap();
    let arch = std::env::consts::ARCH;
    let asset = |name: String| {
        serde_json::json!({"name": name, "size": file.len(), "digest": format!("sha256:{sum}"),
            "browser_download_url": format!("{address}/ge-files/{tag}/{name}")})
    };
    serde_json::json!({
        "tag_name": tag, "name": title, "prerelease": false, "draft": false,
        "published_at": "2026-12-14T19:26:15Z",
        "assets": [
            asset(format!("{tag}-other.tar.gz")),
            asset(format!("{tag}-{arch}.sha512sum")),
            asset(format!("{tag}-{arch}.tar.gz")),
        ]
    })
}
