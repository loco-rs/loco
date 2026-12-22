//! The app's migrations, in order. `cargo loco generate migration` appends here.
loco_rs::orm::migrations!(crate = loco_rs::orm;
    m20261222_025322_create_users_and_sessions,
    m20261222_025323_posts,
    // inject-above (do not remove this comment)
);
