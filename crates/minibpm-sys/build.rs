//! The original C++ MiniBPM, compiled only with the `original` feature
//! (test builds, to check the Rust port against it; see src/lib.rs), and
//! never for a browser (wasm32), which has no C++ toolchain to link it with.
//! `cfg(minibpm)` says it is here.
fn main() {
    println!("cargo::rustc-check-cfg=cfg(minibpm)");
    if std::env::var_os("CARGO_FEATURE_ORIGINAL").is_none() { return; }
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") { return; }
    println!("cargo::rustc-cfg=minibpm");
    cc::Build::new()
        .cpp(true)
        .include("vendor")
        .file("vendor/MiniBpm.cpp")
        .file("vendor/minibpm_c.cpp")
        .flag_if_supported("-std=c++14")
        .flag_if_supported("-O2")
        .flag_if_supported("-fno-exceptions")
        .compile("minibpm");
}
