//! The app's migrations, in order. `cargo loco generate migration` appends here.
loco_rs::orm::migrations!(crate = loco_rs::orm;
    m20220101_000001_users,
    m20261214_105109_posts,
    // inject-above (do not remove this comment)
);
