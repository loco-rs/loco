// Hand-written (diesel_cli not installed). This is what `diesel print-schema`
// would emit for migrations/*/up.sql, except `id` is BigInt: print-schema maps a
// SQLite `INTEGER PRIMARY KEY` to `Integer` (i32) unless
// `sqlite_integer_primary_key_is_bigint = true` is set in diesel.toml.

diesel::table! {
    users (id) {
        id -> BigInt,
        email -> Text,
        name -> Text,
        created_at -> Timestamp,
    }
}

diesel::table! {
    posts (id) {
        id -> BigInt,
        user_id -> BigInt,
        title -> Text,
        body -> Nullable<Text>,
        votes -> BigInt,
        published_at -> Nullable<Timestamp>,
        created_at -> Timestamp,
        updated_at -> Timestamp,
    }
}

diesel::joinable!(posts -> users (user_id));
diesel::allow_tables_to_appear_in_same_query!(users, posts);
