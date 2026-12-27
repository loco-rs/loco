//! The app's migrations, in order. `cargo loco generate migration` appends here.
loco_rs::orm::migrations!(crate = loco_rs::orm;
    m20220101_000001_users,
    m20261215_221637_posts,
    m20261215_221651_comments,
    m20261215_221704_tags,
    m20261215_221716_create_join_table_posts_and_tags,
    m20261215_221729_rename_body_to_content_on_posts,
    // inject-above (do not remove this comment)
);
