//! `associations/eager_load_includes_full_sti_class_test.rb` (unit XI, D2809).
//!
//! Rails flips `ActiveRecord::Base.store_full_sti_class` / `store_full_class_name` at run time. Here
//! the stored name is a declaration: `XiNsPostFull` stores `Namespaced::Post` in a polymorphic
//! reference, `XiNsPostShort` stores `Post`, both over `posts`. Reading through the other
//! declaration is the flipped setting. `store_full_sti_class` does not touch a polymorphic
//! reference, so both reads see the tagging (`:30`, `:34`). That setting has no declaration here: only a
//! subtype has a stored STI name, and `Namespaced::Post` is a base model. So the two reads of each
//! test of the first group are the same call; that the flip changes nothing is not exercised.
use loco_orm_conformance::ar::assoc::xi::{
    XiNsPostFull, XiNsPostShort, XiNsTagging, XiNsTaggingTaggable,
};
use loco_orm_conformance::prelude::*;

/// `Namespaced::Post.create(..)` and `post.create_tagging!` (the setup).
async fn setup(tx: &Transaction<'_>) -> XiNsTagging {
    let post = XiNsPostFull::new()
        .set(XiNsPostFull::title, "Great stuff")
        .set(XiNsPostFull::body, "This is not")
        .set(XiNsPostFull::author_id, 1)
        .create()
        .on(tx)
        .await
        .unwrap();
    XiNsTagging::new()
        .set(
            XiNsTagging::taggable,
            XiNsTaggingTaggable::XiNsPostFull(post.id),
        )
        .create()
        .on(tx)
        .await
        .unwrap()
}

async fn plain(tx: &Transaction<'_>, short: bool) -> Option<XiNsTagging> {
    if short {
        let post = XiNsPostShort::find_by(XiNsPostShort::title.eq("Great stuff"))
            .on(tx)
            .await
            .unwrap()
            .unwrap();
        post.related(XiNsPostShort::tagging)
            .first()
            .on(tx)
            .await
            .unwrap()
            .map(crate::common::model_of)
    } else {
        let post = XiNsPostFull::find_by(XiNsPostFull::title.eq("Great stuff"))
            .on(tx)
            .await
            .unwrap()
            .unwrap();
        post.related(XiNsPostFull::tagging)
            .first()
            .on(tx)
            .await
            .unwrap()
            .map(crate::common::model_of)
    }
}

async fn loaded(tx: &Transaction<'_>, short: bool, eager: bool) -> Option<XiNsTagging> {
    macro_rules! read {
        ($post:ident) => {{
            if eager {
                $post::query()
                    .filter($post::title.eq("Great stuff"))
                    .eager_load($post::tagging)
                    .first()
                    .on(tx)
                    .await
                    .unwrap()
                    .unwrap()
                    .tagging()
                    .cloned()
                    .map(crate::common::model_of)
            } else {
                $post::query()
                    .filter($post::title.eq("Great stuff"))
                    .includes($post::tagging)
                    .first()
                    .on(tx)
                    .await
                    .unwrap()
                    .unwrap()
                    .tagging()
                    .cloned()
                    .map(crate::common::model_of)
            }
        }};
    }
    if short {
        read!(XiNsPostShort)
    } else {
        read!(XiNsPostFull)
    }
}

// ---- FullStiClassNamesSharedTest: the reference is by `taggable_type = 'Namespaced::Post'` either way ----

#[tokio::test]
async fn associations__eager_load_includes_full_sti_class__test_class_names() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    setup(&tx).await;
    check("L30", &plain(&tx, false).await);
    check("L34", &plain(&tx, false).await);
}

#[tokio::test]
async fn associations__eager_load_includes_full_sti_class__test_class_names_with_includes() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    setup(&tx).await;
    check("L40", &loaded(&tx, false, false).await);
    check("L44", &loaded(&tx, false, false).await);
}

#[tokio::test]
async fn associations__eager_load_includes_full_sti_class__test_class_names_with_eager_load() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    setup(&tx).await;
    check("L50", &loaded(&tx, false, true).await);
    check("L54", &loaded(&tx, false, true).await);
}

/// `Tagging.find_by(taggable: post)`: the typed `taggable` filter writes the declared name.
#[tokio::test]
async fn associations__eager_load_includes_full_sti_class__test_class_names_with_find_by() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    setup(&tx).await;
    let post = XiNsPostFull::find_by(XiNsPostFull::title.eq("Great stuff"))
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let by = || {
        XiNsTagging::find_by(XiNsTagging::taggable.eq(XiNsTaggingTaggable::XiNsPostFull(post.id)))
            .on(&tx)
    };
    check("L61", &by().await.unwrap());
    check("L64", &by().await.unwrap());
}

// ---- PolymorphicFullClassNamesSharedTest: the other spelling finds nothing -------------------------------

#[tokio::test]
async fn associations__eager_load_includes_full_sti_class__test_class_names_2() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    setup(&tx).await;
    check("L102", &plain(&tx, true).await);
    check("L106", &plain(&tx, false).await);
}

#[tokio::test]
async fn associations__eager_load_includes_full_sti_class__test_class_names_with_includes_2() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    setup(&tx).await;
    check("L112", &loaded(&tx, true, false).await);
    check("L116", &loaded(&tx, false, false).await);
}

#[tokio::test]
async fn associations__eager_load_includes_full_sti_class__test_class_names_with_eager_load_2() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    setup(&tx).await;
    check("L122", &loaded(&tx, true, true).await);
    check("L126", &loaded(&tx, false, true).await);
}

#[tokio::test]
async fn associations__eager_load_includes_full_sti_class__test_class_names_with_find_by_2() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    setup(&tx).await;
    let post = XiNsPostFull::find_by(XiNsPostFull::title.eq("Great stuff"))
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let by = |short: bool| {
        let taggable = if short {
            XiNsTaggingTaggable::XiNsPostShort(Id::new(post.id.into_inner()))
        } else {
            XiNsTaggingTaggable::XiNsPostFull(post.id)
        };
        XiNsTagging::find_by(XiNsTagging::taggable.eq(taggable)).on(&tx)
    };
    check("L133", &by(true).await.unwrap());
    check("L136", &by(false).await.unwrap());
}
