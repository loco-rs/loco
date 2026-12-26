use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("posts", |table| {
            table.id();
            table.foreign_id("user_id").constrained();
            table.string("title");
            table.text("body").nullable();
            table.big_integer("votes").default(0);
            table.timestamp("published_at").nullable();
            // `timestamps()` makes both nullable (docs/schema.md:149); the brief wants NOT NULL.
            table.timestamp("created_at");
            table.timestamp("updated_at");
        })
        .await
}
