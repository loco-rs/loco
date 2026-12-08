// A signing purpose is a marker type (`purpose!`), never a string.
use loco_orm::Signing;

fn signing() -> Signing {
    Signing::new().purpose("v1")
}

fn main() {}
