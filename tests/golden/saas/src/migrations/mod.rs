//! The app's migrations, in order. `cargo loco generate migration` appends here.
loco_rs::orm::migrations!(crate = loco_rs::orm;
    m20270101_135847_create_users_and_sessions,
    m20270101_135850_create_posts,
    // inject-above (do not remove this comment)
);
