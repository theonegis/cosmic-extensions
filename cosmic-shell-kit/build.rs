// SPDX-License-Identifier: GPL-3.0-only
use std::{env, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=../cosmic-tabler-icons/generate.py");
    println!("cargo:rerun-if-changed=../cosmic-tabler-icons/assets");
    let status = Command::new("python3")
        .args(["-B", "../cosmic-tabler-icons/generate.py", "--shell-kit"])
        .arg(env::var_os("OUT_DIR").unwrap())
        .status()
        .expect("Python 3 is needed to generate the bundled Tabler icons");
    assert!(status.success(), "Tabler generation failed");
}
