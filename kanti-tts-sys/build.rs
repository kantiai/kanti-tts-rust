use std::env;
use std::path::PathBuf;

fn main() {
    let here = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    // The packed crate has its own engine folder. A clone of kanti-sdk shares ../../engine.
    let packed = here.join("engine");
    let engine = if packed.join("kt.c").exists() { packed } else { here.join("../../engine") };

    println!("cargo:rerun-if-changed={}", engine.display());
    println!("cargo:rerun-if-changed=src/engine.c");

    let mut build = cc::Build::new();
    build
        .file("src/engine.c")
        .file(engine.join("g2p.c"))
        .include(&engine)
        .opt_level(3)
        .warnings(false);
    if build.get_compiler().is_like_msvc() {
        build.flag("/fp:precise");
    } else {
        build.std("c99").flag("-ffp-contract=off");
    }
    build.compile("kanti_tiny_engine");

    let os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if os != "windows" && os != "none" {
        println!("cargo:rustc-link-lib=m");
    }
}
