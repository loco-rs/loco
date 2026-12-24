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
    #[cfg(feature = "cli")]
    app_update_templates();
}

/// For `cargo loco app update`: `loco new`'s templates, and what its script
/// copies for every choice. Both come from the `loco` crate, a build dependency
/// so that the script engine is never part of an application.
#[cfg(feature = "cli")]
fn app_update_templates() {
    use std::{fs, path::Path, path::PathBuf};

    fn copy(from: &Path, to: &Path) {
        fs::create_dir_all(to).expect("create the template directory");
        for entry in fs::read_dir(from).expect("read the templates") {
            let entry = entry.expect("a template");
            let target = to.join(entry.file_name());
            if entry.path().is_dir() {
                copy(&entry.path(), &target);
            } else {
                fs::copy(entry.path(), target).expect("copy a template");
            }
        }
    }

    println!("cargo::rerun-if-changed=build.rs");
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let templates = loco_new::generator::extract_default_template().expect("extract the templates");
    let target = out.join("base_template");
    fs::remove_dir_all(&target).ok();
    copy(&templates.root, &target);
    fs::remove_dir_all(&templates.root).ok();

    let operations = loco_new::generator::operations::record().expect("run the template script");
    let json = serde_json::json!({ "lists": operations.lists, "keys": operations.keys });
    fs::write(out.join("app_update_ops.json"), json.to_string()).expect("write the operations");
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
