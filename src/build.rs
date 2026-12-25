#[cfg(feature = "embedded-assets")]
use std::{env, path::Path};

fn main() {
    // `loco_db`: the database layer (loco-orm, migrations, the `db` commands)
    // is compiled in. It follows the driver features rather than a feature of
    // its own, so no feature can switch the layer on without a driver.
    println!("cargo::rustc-check-cfg=cfg(loco_db)");
    if feature("SQLITE") || feature("POSTGRES") {
        println!("cargo::rustc-cfg=loco_db");
    } else if feature("CONSOLE") {
        println!(
            "cargo::error=the `console` feature of loco-rs is a prompt over the app's models: it \
             needs `sqlite` or `postgres` too"
        );
    }
    // `loco_opendal`: OpenDAL is compiled in, for a cloud storage backend or
    // the `storage_opendal` compatibility name.
    println!("cargo::rustc-check-cfg=cfg(loco_opendal)");
    if feature("STORAGE_S3")
        || feature("STORAGE_AZURE")
        || feature("STORAGE_GCS")
        || feature("STORAGE_OPENDAL")
    {
        println!("cargo::rustc-cfg=loco_opendal");
    }

    #[cfg(feature = "embedded-assets")]
    embedded_assets_main();
}

fn feature(name: &str) -> bool {
    std::env::var_os(format!("CARGO_FEATURE_{name}")).is_some()
}

#[cfg(feature = "embedded-assets")]
fn embedded_assets_main() {
    // Import the embedded_assets module from the build directory
    #[path = "build/embedded_assets.rs"]
    mod embedded_assets;
    use embedded_assets::build_static_assets;

    // Get OUT_DIR environment variable - this is required for build scripts
    let out_dir = env::var("OUT_DIR").unwrap_or_else(|e| {
        // This should trigger a build failure
        panic!("OUT_DIR environment variable not set: {e}");
    });

    // Convert to a path
    let out_dir_path = Path::new(&out_dir);

    // Call the build_static_assets function with the OUT_DIR
    build_static_assets(out_dir_path);
}
