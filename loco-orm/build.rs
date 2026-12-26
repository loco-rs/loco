fn main() {
    if std::env::var_os("CARGO_FEATURE_SQLITE").is_none()
        && std::env::var_os("CARGO_FEATURE_POSTGRES").is_none()
    {
        println!("cargo::error=loco-orm needs at least one of the features `sqlite` or `postgres`");
    }
}
