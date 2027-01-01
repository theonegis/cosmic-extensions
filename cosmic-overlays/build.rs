use std::{env, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=src/frost.c");
    println!("cargo:rerun-if-changed=src/desktop-overlap.c");
    println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let root = pkg_config::get_variable("wayland-protocols", "pkgdatadir").unwrap();
    let xml = format!("{root}/staging/ext-background-effect/ext-background-effect-v1.xml");
    println!("cargo:rerun-if-changed={xml}");
    for (kind, name) in [
        ("client-header", "background.h"),
        ("private-code", "background.c"),
    ] {
        assert!(
            Command::new("wayland-scanner")
                .args([kind, &xml])
                .arg(out.join(name))
                .status()
                .unwrap()
                .success()
        );
    }
    let mut c = cc::Build::new();
    for lib in ["gtk4-wayland", "wayland-client"] {
        c.includes(
            pkg_config::Config::new()
                .cargo_metadata(false)
                .probe(lib)
                .unwrap()
                .include_paths,
        );
    }
    c.include(&out)
        .file(out.join("background.c"))
        .file("src/frost.c")
        .file("src/desktop-overlap.c")
        .flag("-Wno-unused-parameter")
        .compile("frost");
    println!("cargo:rustc-link-lib=gtk4-layer-shell");
    println!("cargo:rustc-link-lib=wayland-client");
}
