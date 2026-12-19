// Two migration modules with one version do not compile (SPEC §10.1).

mod migrations {
    loco_orm::migrations![m20260101_000001_create_posts, m20260101_000001_create_tags];
}

fn main() {}
