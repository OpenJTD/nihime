use std::{env, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=Host.m");
    if env::var("CARGO_CFG_TARGET_OS").unwrap() != "macos" {
        return;
    }
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").unwrap().as_str() {
        "aarch64" => "arm64",
        "x86_64" => "x86_64",
        other => panic!("unsupported Mac architecture {other}"),
    };
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let obj = out.join("Host.o");
    let mut clang = Command::new("xcrun");
    clang.args([
        "--sdk",
        "macosx",
        "clang",
        "-arch",
        arch,
        "-mmacosx-version-min=11.0",
        "-fobjc-arc",
        "-fblocks",
    ]);
    if env::var("PROFILE").as_deref() == Ok("debug") {
        clang.arg("-DOPENJTD_TEST_PASTEBOARD");
    }
    assert!(
        clang
            .args(["-O2", "-c", "Host.m", "-o"])
            .arg(&obj)
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new("xcrun")
            .args(["libtool", "-static", "-o"])
            .arg(out.join("libOpenJTDHost.a"))
            .arg(obj)
            .status()
            .unwrap()
            .success()
    );
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=OpenJTDHost");
    println!("cargo:rustc-link-lib=framework=AppKit");
    println!("cargo:rustc-link-lib=framework=PDFKit");
}
