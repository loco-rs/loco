/// All of them on, in the repository, adds the guide's models and doctests.
const GUIDE_NEEDS: [&str; 7] = [
    "SQLITE",
    "POSTGRES",
    "YAML",
    "MSGPACK",
    "ENCRYPTION",
    "FIXTURES",
    "CONSOLE",
];

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rustc-check-cfg=cfg(loco_orm_guide)");
    let on = |name: &str| std::env::var_os(format!("CARGO_FEATURE_{name}")).is_some();
    if GUIDE_NEEDS.into_iter().all(on) && std::path::Path::new("src/guide.rs").exists() {
        println!("cargo::rustc-cfg=loco_orm_guide");
    }
    if std::env::var_os("CARGO_FEATURE_SQLITE").is_none()
        && std::env::var_os("CARGO_FEATURE_POSTGRES").is_none()
    {
        println!("cargo::error=loco-orm needs at least one of the features `sqlite` or `postgres`");
    }
}
