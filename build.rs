fn main() {
    // `loco_db`: as in `src/build.rs`, a database driver is on.
    println!("cargo::rustc-check-cfg=cfg(loco_db)");
    println!("cargo::rerun-if-changed=build.rs");
    if feature("SQLITE") || feature("POSTGRES") {
        println!("cargo::rustc-cfg=loco_db");
    }
}

fn feature(name: &str) -> bool {
    std::env::var_os(format!("CARGO_FEATURE_{name}")).is_some()
}
