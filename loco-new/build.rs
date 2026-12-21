//! `include_dir!` does not tell cargo which files it read: without this, an
//! edited template would not rebuild the crate that embeds it.

fn main() {
    println!("cargo::rerun-if-changed=base_template");
}
