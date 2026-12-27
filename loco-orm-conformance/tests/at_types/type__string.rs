//! `type/string_test.rb`: in-place mutation of a loaded string is seen by `Tracked` (SPEC §12.8).
use loco_orm::write::tracked::Tracked;
use loco_orm_conformance::models::Author;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn type__string__test_string_mutations_are_detected() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `klass.create!(name: "Sean")`
    let created = Author::new()
        .set(Author::name, "Sean")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let mut author = Tracked::new(created);
    check("L12", &!author.changed());
    // `author.name << " Griffin"`
    author.name.push_str(" Griffin");
    check("L15", &author.attribute_changed(Author::name));
    // `author.save!`, `author.reload`
    let saved = author
        .original()
        .clone()
        .change()
        .set(Author::name, author.name.clone())
        .update()
        .on(&tx)
        .await
        .unwrap();
    let reloaded = Tracked::new(Author::find(saved.id).on(&tx).await.unwrap());
    check("L20", &reloaded.name);
    check("L21", &!reloaded.changed());
}
