//! `unencrypted_attributes_test.rb`, `encryptable_record_message_pack_serialized_test.rb` (uniqueness is `uniqueness.rs`).
use loco_orm::encryption_context::without_encryption;
use loco_orm::msgpack::EncryptedBinary;
use loco_orm::Encrypted;
use loco_orm_conformance::oracle::check_holds;
use loco_orm_conformance::prelude::*;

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
    let raw = PostDisk::find(Id::new(*post.id.get()))
        .on(&tx)
        .await
        .unwrap();
    for round in 0..2 {
        let base = 4 * round;
        check_held(
            &format!("L15#{base}"),
            &["refute_equal"],
            raw.title != "Other title",
        );
        check_held(
            &format!("L15#{}", base + 1),
            &["refute_equal"],
            raw.title != "Other title",
        );
        check(&format!("L15#{}", base + 2), &dec_title(&raw.title));
        check(
            &format!("L15#{}", base + 3),
            &EncPost::find(post.id).on(&tx).await.unwrap().title.0,
        );
    }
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
    let got = matches!(read, Err(loco_orm::error::Error::Decode { .. })).then_some("decryption");
    check_raised("L23", "ActiveRecord::Encryption::Errors::Decryption", got);
}

/// `assert_encrypted_attribute` for a binary column: eight assertions from `occ` of `line`.
fn aeb(line: &str, occ: usize, clear: &[u8], stored: &[u8], read: &[u8]) {
    for round in 0..2 {
        let base = occ + 4 * round;
        check_held(
            &format!("{line}#{base}"),
            &["refute_equal"],
            clear != stored,
        );
        check_held(
            &format!("{line}#{}", base + 1),
            &["refute_equal"],
            clear != stored,
        );
        check(&format!("{line}#{}", base + 2), &read.to_vec());
        check(&format!("{line}#{}", base + 3), &clear.to_vec());
    }
}

async fn binary_book(tx: &Transaction<'_>, clear: Vec<u8>) -> (Vec<u8>, Vec<u8>) {
    let book = LogoBook::new()
        .set(LogoBook::logo, Some(EncryptedBinary::new(clear)))
        .create()
        .on(tx)
        .await
        .unwrap();
    let stored = LogoDisk::find(Id::new(*book.id.get()))
        .on(tx)
        .await
        .unwrap()
        .logo
        .unwrap();
    let read = LogoBook::find(book.id)
        .on(tx)
        .await
        .unwrap()
        .logo
        .unwrap()
        .0;
    (stored, read)
}

#[tokio::test]
async fn encryption__encryptable_record_message_pack_serialized__test_binary_data_can_be_serialized_with_message_pack(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let all: Vec<u8> = (0..=255u8).collect();
    let (stored, read) = binary_book(&tx, all.clone()).await;
    aeb("L14", 0, &all, &stored, &read);
}

#[tokio::test]
async fn encryption__encryptable_record_message_pack_serialized__test_binary_data_can_be_encrypted_uncompressed_and_serialized_with_message_pack(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let low: Vec<u8> = (0..=127u8).collect();
    let high: Vec<u8> = (128..=255u8).collect();
    let (stored, read) = binary_book(&tx, low.clone()).await;
    aeb("L22", 0, &low, &stored, &read);
    let (stored, read) = binary_book(&tx, high.clone()).await;
    aeb("L23", 0, &high, &stored, &read);
}

/// The turns the recorded threads took (one digit per unit: an `assert_encrypted_attribute` round is four checks,
/// an `assert_not_encrypted_attribute` two). Each thread runs `E E N` per post; the interleaving is the scheduler's,
/// and the recorded keys count in the order the checks happened.
const TURNS: &str =
    "012102222222222222222222222222222200000000000000000000000000001111111111111111111111111111";
/// The same on the PostgreSQL recording, where the scheduler took other turns.
const TURNS_POSTGRES: &str =
    "001120020220020220020220020220020220020220020220020220020220211211111111111111111111111111";

/// What one thread saw of its ten posts.
struct Seen {
    clear: String,
    stored: String,
    decrypted: String,
    after_value: String,
    after_stored: String,
}

/// One thread of the Rails test: read the last ten posts it inserted, then check and decrypt each.
async fn thread_encrypting_and_decrypting(
    tx: &Transaction<'_>,
    label: usize,
    posts: Vec<EncPost>,
) -> Vec<Seen> {
    let mut seen = Vec::new();
    for (index, post) in posts.into_iter().enumerate() {
        let clear = format!("Article {index} (thread {label})");
        let stored = raw_title(tx, &post).await;
        let decrypted = Encrypted::<Plain>::decrypt_text(&stored).unwrap();
        let post = post.decrypt().on(tx).await.unwrap();
        let after_value = EncPost::find(post.id).on(tx).await.unwrap().title.0;
        let after_stored = raw_title(tx, &post).await;
        seen.push(Seen {
            clear,
            stored,
            decrypted,
            after_value,
            after_stored,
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
    let seen = [one, two, three];
    // The checks, in the order the recorded threads made them.
    let mut turn = [0usize; 3];
    let (mut at21, mut at23) = (0usize, 0usize);
    let turns = if cx.db().dialect() == loco_orm::Dialect::Postgres {
        TURNS_POSTGRES
    } else {
        TURNS
    };
    for digit in turns.chars() {
        let thread = digit.to_digit(10).unwrap() as usize;
        let unit = turn[thread];
        turn[thread] += 1;
        let post = &seen[thread][unit / 3];
        match unit % 3 {
            0 | 1 => {
                let line = "L21";
                let clear = &post.clear;
                for (offset, held) in [(0, clear != &post.stored), (1, clear != &post.stored)] {
                    check_held(
                        &format!("{line}#{}", at21 + offset),
                        &["refute_equal"],
                        held,
                    );
                }
                check(&format!("{line}#{}", at21 + 2), &post.decrypted);
                check(&format!("{line}#{}", at21 + 3), clear);
                at21 += 4;
            }
            _ => {
                check(&format!("L23#{at23}"), &post.after_value);
                check(&format!("L23#{}", at23 + 1), &post.after_stored);
                at23 += 2;
            }
        }
    }
}
