//! The app's migrations, in order. `cargo loco generate migration` appends here.
loco_rs::orm::migrations!(crate = loco_rs::orm;
    m20220101_000001_users,
    m20260704_113036_posts,
    m20261223_000000_sessions,
);
