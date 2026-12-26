//! `enum_test.rb` rows reopened in the sprint (XL, D3113): the scopes, predicates and bang setters Rails' `enum`
//! generates, as `#[db_enum(.., on(Model::column, prefix, suffix, scopes, instance_methods))]`.
use super::models::*;
use loco_orm::prelude::*;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["books", "authors", "author_addresses"];

async fn awdr(tx: &impl Executor) -> EBook {
    EBook::find(1).on(tx).await.unwrap()
}

// ---- `enum :status, [:value_1], prefix: true` and `suffix: true` on two columns -----------------------------------

#[db_enum(int, on(AffixBook::status, prefix = true))]
pub enum PrefixedStatus {
    #[method_name("value_1")]
    Value1 = 0,
}

#[db_enum(int, on(AffixBook::last_read, prefix = true))]
pub enum PrefixedRead {
    #[method_name("value_1")]
    Value1 = 0,
}

#[db_enum(int, on(SuffixBook::status, suffix = true))]
pub enum SuffixedStatus {
    #[method_name("value_1")]
    Value1 = 0,
}

#[db_enum(int, on(SuffixBook::last_read, suffix = true))]
pub enum SuffixedRead {
    #[method_name("value_1")]
    Value1 = 0,
}

#[model(table_name = "books")]
pub struct AffixBook {
    pub id: Id<AffixBook, i32>,
    #[column(default)]
    pub status: Option<PrefixedStatus>,
    #[column(default)]
    pub last_read: Option<PrefixedRead>,
}

#[model(table_name = "books")]
pub struct SuffixBook {
    pub id: Id<SuffixBook, i32>,
    #[column(default)]
    pub status: Option<SuffixedStatus>,
    #[column(default)]
    pub last_read: Option<SuffixedRead>,
}

#[tokio::test]
async fn enum__test_declare_multiple_enums_with_prefix_true() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = AffixBook::find(1).on(&tx).await.unwrap();
    check_held(
        "L722",
        &["assert_respond_to"],
        book.is_status_value_1() == (book.status == Some(PrefixedStatus::Value1)),
    );
    check_held(
        "L723",
        &["assert_respond_to"],
        book.is_last_read_value_1() == (book.last_read == Some(PrefixedRead::Value1)),
    );
}

#[tokio::test]
async fn enum__test_declare_multiple_enums_with_suffix_true() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = SuffixBook::find(1).on(&tx).await.unwrap();
    check_held(
        "L736",
        &["assert_respond_to"],
        book.is_value_1_status() == (book.status == Some(SuffixedStatus::Value1)),
    );
    check_held(
        "L737",
        &["assert_respond_to"],
        book.is_value_1_last_read() == (book.last_read == Some(SuffixedRead::Value1)),
    );
}

// ---- the generated names of `Book` -------------------------------------------------------------------------------

/// `enum :difficulty, [:easy, :medium, :hard], suffix: :to_read`: the scope, predicate and bang setter of each value.
#[tokio::test]
async fn enum__test_enum_methods_with_custom_suffix_defined() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await;
    let scoped = |q: Query<EBook>| async { q.count().on(&tx).await.is_ok() };
    check_held(
        "L782",
        &["assert_respond_to"],
        scoped(EBook::easy_to_read()).await,
    );
    check_held(
        "L783",
        &["assert_respond_to"],
        scoped(EBook::medium_to_read()).await,
    );
    check_held(
        "L784",
        &["assert_respond_to"],
        scoped(EBook::hard_to_read()).await,
    );
    check_held(
        "L786",
        &["assert_respond_to"],
        book.is_easy_to_read() == (book.difficulty == Some(Difficulty::Easy)),
    );
    check_held(
        "L787",
        &["assert_respond_to"],
        book.is_medium_to_read() == (book.difficulty == Some(Difficulty::Medium)),
    );
    check_held(
        "L788",
        &["assert_respond_to"],
        book.is_hard_to_read() == (book.difficulty == Some(Difficulty::Hard)),
    );
    let saved = book.set_easy_to_read().on(&tx).await;
    check_held("L790", &["assert_respond_to"], saved.is_ok());
    let saved = book.set_medium_to_read().on(&tx).await;
    check_held("L791", &["assert_respond_to"], saved.is_ok());
    let saved = book.set_hard_to_read().on(&tx).await;
    check_held("L792", &["assert_respond_to"], saved.is_ok());
}

/// `enum :status, { proposed: 0, written: 1 }, prefix: true`.
#[db_enum(int, on(PrefixBook::status, prefix = true))]
pub enum ProposedStatus {
    Proposed = 0,
    Written = 1,
}

/// `enum :last_read, { unread: 0, reading: 1, read: 2 }, prefix: :being`.
#[db_enum(int, on(PrefixBook::last_read, prefix = "being"))]
pub enum BeingRead {
    Unread = 0,
    Reading = 1,
    Read = 2,
}

#[model(table_name = "books")]
pub struct PrefixBook {
    pub id: Id<PrefixBook, i32>,
    #[column(default)]
    pub status: Option<ProposedStatus>,
    #[column(default)]
    pub last_read: Option<BeingRead>,
}

#[tokio::test]
async fn enum__test_query_state_by_predicate_with_prefix_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = PrefixBook::find(1).on(&tx).await.unwrap();
    check_held(
        "L923",
        &["assert_respond_to"],
        book.is_status_proposed() == (book.status == Some(ProposedStatus::Proposed)),
    );
    check_held(
        "L924",
        &["assert_respond_to"],
        book.is_being_unread() == (book.last_read == Some(BeingRead::Unread)),
    );
}

/// `enum :cover, { hard: 0, soft: 1 }, suffix: true`. `books.cover` is a text column, so the values are stored as text.
#[db_enum(text, on(CoverBook::cover, suffix = true))]
pub enum SuffixedCover {
    #[stored("0")]
    Hard,
    #[stored("1")]
    Soft,
}

/// `enum :difficulty, { easy: 0, medium: 1, hard: 2 }, suffix: :to_read`.
#[db_enum(int, on(CoverBook::difficulty, suffix = "to_read"))]
pub enum DifficultyToRead {
    Easy = 0,
    Medium = 1,
    Hard = 2,
}

#[model(table_name = "books")]
pub struct CoverBook {
    pub id: Id<CoverBook, i32>,
    #[column(default)]
    pub cover: Option<SuffixedCover>,
    #[column(default)]
    pub difficulty: Option<DifficultyToRead>,
}

#[tokio::test]
async fn enum__test_query_state_by_predicate_with_suffix() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = CoverBook::new()
        .set(CoverBook::cover, Some(SuffixedCover::Hard))
        .set(CoverBook::difficulty, Some(DifficultyToRead::Easy))
        .create()
        .on(&tx)
        .await
        .unwrap();
    check_held(
        "L935",
        &["assert_respond_to"],
        book.is_hard_cover() && !book.is_soft_cover(),
    );
    check_held(
        "L936",
        &["assert_respond_to"],
        book.is_easy_to_read() && !book.is_hard_to_read(),
    );
}

/// `enum :status, [:proposed, :written, :published]` whose methods the model writes itself: without
/// `instance_methods = false` the generated `set_published` would be a second definition of the name.
#[db_enum(int, on(OverwritingBook::status, instance_methods = false))]
pub enum OverwrittenStatus {
    Proposed = 0,
    Written = 1,
    Published = 2,
}

#[model(table_name = "books")]
pub struct OverwritingBook {
    pub id: Id<OverwritingBook, i32>,
    #[column(default)]
    pub status: Option<OverwrittenStatus>,
}

impl OverwritingBook {
    /// `def published!; super; "do publish work..."; end`.
    async fn set_published<X>(&mut self, db: &X) -> Result<&'static str>
    where
        X: Executor + loco_orm::__private::Suits<<Self as Model>::Write>,
    {
        *self = self
            .change()
            .set(Self::status, Some(OverwrittenStatus::Published))
            .update()
            .on(db)
            .await?;
        Ok("do publish work...")
    }
}

#[tokio::test]
async fn enum__test_enum_methods_are_overwritable() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut book = OverwritingBook::find(1).on(&tx).await.unwrap();
    check("L191", &book.set_published(&tx).await.unwrap());
    check("L192", &(book.status == Some(OverwrittenStatus::Published)));
}

// ---- scopes named like methods ---------------------------------------------------------------------------------------

#[db_enum(int, on(Cat::status))]
pub enum Breed {
    #[method_name("American_Bobtail")]
    AmericanBobtail = 0,
    #[method_name("Balinese_Javanese")]
    BalineseJavanese = 1,
}

/// Rails' `cats` table is not in the recorded schema; a `books` integer column carries the same enum.
#[model(table_name = "books")]
pub struct Cat {
    pub id: Id<Cat, i32>,
    #[column(default)]
    pub status: Option<Breed>,
}

#[tokio::test]
async fn enum__test_scopes_are_named_like_methods() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    check_held(
        "L975",
        &["assert_respond_to"],
        Cat::American_Bobtail().count().on(&tx).await.is_ok(),
    );
    check_held(
        "L976",
        &["assert_respond_to"],
        Cat::Balinese_Javanese().count().on(&tx).await.is_ok(),
    );
}

// ---- warnings of auto-generated negative scopes ---------------------------------------------------------------------

/// Each class of these tests names itself `Book`.
mod warn {
    pub mod clash {
        use loco_orm::prelude::*;

        #[db_enum(int, on(Book::status))]
        pub enum Clash {
            Sent = 0,
            NotSent = 1,
        }

        #[model(table_name = "books")]
        pub struct Book {
            pub id: Id<Book, i32>,
            #[column(default)]
            pub status: Option<Clash>,
        }
    }

    pub mod reversed {
        use loco_orm::prelude::*;

        #[db_enum(int, on(Book::status))]
        pub enum Clash {
            NotSent = 0,
            Sent = 1,
        }

        #[model(table_name = "books")]
        pub struct Book {
            pub id: Id<Book, i32>,
            #[column(default)]
            pub status: Option<Clash>,
        }
    }

    pub mod alone {
        use loco_orm::prelude::*;

        #[db_enum(int, on(Book::status))]
        pub enum NoClash {
            NotSent = 0,
        }

        #[model(table_name = "books")]
        pub struct Book {
            pub id: Id<Book, i32>,
            #[column(default)]
            pub status: Option<NoClash>,
        }
    }

    pub mod without_scopes {
        use loco_orm::prelude::*;

        #[db_enum(int, on(Book::status, scopes = false))]
        pub enum OptedOut {
            NotSent = 0,
            Sent = 1,
        }

        #[model(table_name = "books")]
        pub struct Book {
            pub id: Id<Book, i32>,
            #[column(default)]
            pub status: Option<OptedOut>,
        }
    }
}

#[tokio::test]
async fn enum__test_enum_logs_a_warning_if_auto_generated_negative_scopes_would_clash_with_other_enum_names(
) {
    let _cx = Cx::new(&[]).await;
    check("L1069", &warn::clash::Book::status_enum_warnings());
}

#[tokio::test]
async fn enum__test_enum_logs_a_warning_if_auto_generated_negative_scopes_would_clash_with_other_enum_names_regardless_of_order(
) {
    let _cx = Cx::new(&[]).await;
    check("L1093", &warn::reversed::Book::status_enum_warnings());
}

#[tokio::test]
async fn enum__test_enum_doesn_t_log_a_warning_if_no_clashes_detected() {
    let _cx = Cx::new(&[]).await;
    check("L1111", &warn::alone::Book::status_enum_warnings());
}

#[tokio::test]
async fn enum__test_enum_doesn_t_log_a_warning_if_opting_out_of_scopes() {
    let _cx = Cx::new(&[]).await;
    check("L1131", &warn::without_scopes::Book::status_enum_warnings());
}
