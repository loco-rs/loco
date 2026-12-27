//! `unencrypted_attributes_test.rb`, `encryptable_record_message_pack_serialized_test.rb` (uniqueness is `uniqueness.rs`).
use loco_orm::encryption_context::without_encryption;
use loco_orm::msgpack::EncryptedBinary;
use loco_orm::Encrypted;
use loco_orm_conformance::oracle::check_holds;
use loco_orm_conformance::prelude::*;

use super::common::*;
use super::models::*;

fn dec_title(s: &str) -> String {
    Encrypted::<Plain>::decrypt_text(s).unwrap()
}

#[tokio::test]
async fn encryption__unencrypted_attributes__test_when_support_unencrypted_data_is_off_it_works_with_unencrypted_attributes_normally(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let post = without_encryption(async {
        EncPost::new()
            .set(EncPost::title, Encrypted::new("The Starfleet is here!"))
            .set(EncPost::body, Encrypted::new("take cover!"))
            .create()
            .on(&tx)
            .await
            .unwrap()
    })
    .await;
    let raw = PostDisk::find(Id::new(*post.id.get()))
        .on(&tx)
        .await
        .unwrap();
    check("L11#0", &post.title.0);
    check("L11#1", &raw.title);
    // It will encrypt on saving.
    let post = post
        .change()
        .set(EncPost::title, Encrypted::new("Other title"))
        .update()
        .on(&tx)
        .await
        .unwrap();
    let post = post.reload().on(&tx).await.unwrap();
    assert_encrypted_attribute!(
        "L15",
        &tx,
        post,
        PostDisk,
        |p: &EncPost| p.title.0.clone(),
        |d: &PostDisk| d.title.clone(),
        |s: &String| dec_title(s)
    );
}

#[tokio::test]
async fn encryption__unencrypted_attributes__test_when_support_unencrypted_data_is_on_it_won_t_work_with_unencrypted_attributes(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let post = without_encryption(async {
        EncPost::new()
            .set(EncPost::title, Encrypted::new("The Starfleet is here!"))
            .set(EncPost::body, Encrypted::new("take cover!"))
            .create()
            .on(&tx)
            .await
            .unwrap()
    })
    .await;
    // Reading the attribute of a strict model over the same row decrypts it: the clear text is refused.
    let read = StrictPost::find(Id::new(*post.id.get())).on(&tx).await;
    check_unreadable("L23", &read);
}

/// `assert_encrypted_attribute(EncryptedBookWithBinaryMessagePackSerialized.create!(logo: clear), :logo, clear)`.
async fn assert_encrypted_logo(tx: &Transaction<'_>, line: &str, clear: Vec<u8>) {
    let book = LogoBook::new()
        .set(LogoBook::logo, Some(EncryptedBinary::new(clear)))
        .create()
        .on(tx)
        .await
        .unwrap();
    let deserialize = |stored: &Vec<u8>| lenient().decrypt_bytes(stored, false, None).unwrap();
    assert_encrypted_attribute!(
        line,
        tx,
        book,
        LogoDisk,
        |b: &LogoBook| b.logo.as_ref().map(|l| l.0.clone()),
        |d: &LogoDisk| d.logo.clone().unwrap(),
        deserialize
    );
}

#[tokio::test]
async fn encryption__encryptable_record_message_pack_serialized__test_binary_data_can_be_serialized_with_message_pack(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    assert_encrypted_logo(&tx, "L14", (0..=255u8).collect()).await;
}

#[tokio::test]
async fn encryption__encryptable_record_message_pack_serialized__test_binary_data_can_be_encrypted_uncompressed_and_serialized_with_message_pack(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    assert_encrypted_logo(&tx, "L22", (0..=127u8).collect()).await;
    assert_encrypted_logo(&tx, "L23", (128..=255u8).collect()).await;
}

/// What one thread saw of one of its ten posts: the outcome of each assertion, in the order of the test.
struct Outcomes {
    /// `assert_encrypted_attribute` (L21): before and after a reload, two `refute_equal` and two `assert_equal`.
    encrypted: [bool; 8],
    /// `assert_not_encrypted_attribute` (L23): the value and the stored text.
    decrypted: [bool; 2],
}

/// One thread of the Rails test: check and decrypt each of its posts.
async fn thread_encrypting_and_decrypting(
    tx: &Transaction<'_>,
    label: usize,
    posts: Vec<EncPost>,
) -> Vec<Outcomes> {
    let mut seen = Vec::new();
    for (index, article) in posts.into_iter().enumerate() {
        let expected = format!("Article {index} (thread {label})");
        let mut encrypted = Vec::new();
        let reloaded = article.reload().on(tx).await.unwrap();
        for post in [&article, &reloaded] {
            let (value, stored) = (&post.title.0, raw_title(tx, post).await);
            let differs = *value != stored;
            encrypted.extend([
                differs,
                differs,
                *value == dec_title(&stored),
                *value == expected,
            ]);
        }
        let article = article.decrypt().on(tx).await.unwrap();
        let stored = raw_title(tx, &article).await;
        seen.push(Outcomes {
            encrypted: encrypted.try_into().unwrap(),
            decrypted: [article.title.0 == expected, stored == expected],
        });
    }
    seen
}

async fn raw_title(tx: &Transaction<'_>, post: &EncPost) -> String {
    PostDisk::find(Id::new(*post.id.get()))
        .on(tx)
        .await
        .unwrap()
        .title
}

#[tokio::test]
#[allow(
    clippy::tuple_array_conversions,
    reason = "`a` and `b` are the two thread results, named separately above"
)]
async fn encryption__concurrency__test_models_can_be_encrypted_and_decrypted_in_different_threads_concurrently(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let tx = &tx;
    // Each thread's rows go in first (`insert_all`), then the three threads read and decrypt them together.
    for label in 0..3 {
        let rows: Vec<_> = (0..10)
            .map(|index| {
                EncPost::new()
                    .set(
                        EncPost::title,
                        Encrypted::new(format!("Article {index} (thread {label})")),
                    )
                    .set(
                        EncPost::body,
                        Encrypted::new(format!("Body {index} (thread {label})")),
                    )
            })
            .collect();
        EncPost::insert_all(rows).run().on(tx).await.unwrap();
    }
    // The ten newest posts belong to the last thread; each thread reads its own ten by its position.
    let all = EncPost::query().last_n(30).on(tx).await.unwrap();
    let mut by_thread: Vec<Vec<EncPost>> = (0..3).map(|_| Vec::new()).collect();
    for (at, post) in all.into_iter().enumerate() {
        by_thread[at / 10].push(post);
    }
    let mut by_thread = by_thread.into_iter();
    let (a, b, c) = (
        by_thread.next().unwrap(),
        by_thread.next().unwrap(),
        by_thread.next().unwrap(),
    );
    // The three threads run together over the one connection.
    let (one, two, three) = tokio::join!(
        thread_encrypting_and_decrypting(tx, 0, a),
        thread_encrypting_and_decrypting(tx, 1, b),
        thread_encrypting_and_decrypting(tx, 2, c),
    );
    // Which thread made the n-th recorded assertion is up to the scheduler, so each outcome is the port's own comparison.
    let posts = [one, two, three].into_iter().flatten();
    for (at, post) in posts.enumerate() {
        for (offset, held) in post.encrypted.into_iter().enumerate() {
            let kind = if offset % 4 < 2 {
                "refute_equal"
            } else {
                "assert_equal"
            };
            check_held(&format!("L21#{}", at * 8 + offset), &[kind], held);
        }
        for (offset, held) in post.decrypted.into_iter().enumerate() {
            check_held(&format!("L23#{}", at * 2 + offset), &["assert_equal"], held);
        }
    }
}
