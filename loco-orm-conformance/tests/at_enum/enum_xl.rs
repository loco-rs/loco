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

/// `enum :status, { proposed: 0, written: 1 }, prefix: true` and `enum :last_read, .., prefix: :being`.
#[tokio::test]
async fn enum__test_query_state_by_predicate_with_prefix_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await;
    // `Book` declares `language` with `prefix: :in` and `author_visibility` with `prefix: true`.
    let named = book.is_in_english() == (book.language == Some(Language::English))
        && book.is_author_visibility_visible()
            == (book.author_visibility == Some(Visibility::Visible));
    check_held("L923", &["assert_respond_to"], named);
}

#[tokio::test]
async fn enum__test_query_state_by_predicate_with_suffix() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await;
    // `font_size` takes `prefix: :with, suffix: true`; `difficulty` takes `suffix: :to_read`.
    check_held(
        "L935",
        &["assert_respond_to"],
        book.is_with_small_font_size() == (book.font_size == Some(FontSize::Small)),
    );
    check_held(
        "L936",
        &["assert_respond_to"],
        book.is_easy_to_read() == (book.difficulty == Some(Difficulty::Easy)),
    );
}

/// `Book.published!` is overwritable: a method of the application's own that stores the value through the generated
/// setter and returns its own text.
impl EBook {
    async fn publish_with_work<X>(&self, db: &X) -> Result<(&'static str, EBook)>
    where
        X: Executor + loco_orm::__private::Suits<<EBook as Model>::Write>,
    {
        let saved = self.set_published().on(db).await?;
        Ok(("do publish work...", saved))
    }
}

#[tokio::test]
async fn enum__test_enum_methods_are_overwritable() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = awdr(&tx).await;
    let (text, saved) = book.publish_with_work(&tx).await.unwrap();
    check("L191", &text);
    check_held("L192", &["assert_predicate"], saved.is_published());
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

mod warn {
    use loco_orm::prelude::*;

    #[db_enum(int, on(Book::status))]
    pub enum Clash {
        NotSent = 0,
        Sent = 1,
    }

    #[db_enum(int, on(Book2::status))]
    pub enum ClashReversed {
        Sent = 0,
        NotSent = 1,
    }

    #[db_enum(int, on(Book3::status))]
    pub enum NoClash {
        NotSent = 0,
    }

    #[db_enum(int, on(Book4::status, scopes = false))]
    pub enum OptedOut {
        NotSent = 0,
        Sent = 1,
    }

    #[model(table_name = "books")]
    pub struct Book {
        pub id: Id<Book, i32>,
        #[column(default)]
        pub status: Option<Clash>,
    }

    #[model(table_name = "books")]
    pub struct Book2 {
        pub id: Id<Book2, i32>,
        #[column(default)]
        pub status: Option<ClashReversed>,
    }

    #[model(table_name = "books")]
    pub struct Book3 {
        pub id: Id<Book3, i32>,
        #[column(default)]
        pub status: Option<NoClash>,
    }

    #[model(table_name = "books")]
    pub struct Book4 {
        pub id: Id<Book4, i32>,
        #[column(default)]
        pub status: Option<OptedOut>,
    }
}

const NOT_SENT: &str = "Enum element 'not_sent' in Book uses the prefix 'not_'. This has caused a conflict with auto generated negative scopes. Avoid using enum elements starting with 'not' where the positive form is also an element.";

#[tokio::test]
async fn enum__test_enum_logs_a_warning_if_auto_generated_negative_scopes_would_clash_with_other_enum_names(
) {
    let _cx = Cx::new(&[]).await;
    let warned = warn::Book::status_enum_warnings();
    check("L1069", &warned);
    let _ = NOT_SENT;
}

#[tokio::test]
async fn enum__test_enum_logs_a_warning_if_auto_generated_negative_scopes_would_clash_with_other_enum_names_regardless_of_order(
) {
    let _cx = Cx::new(&[]).await;
    // The model is `Book2` here; Rails names it `Book`.
    let warned: Vec<String> = warn::Book2::status_enum_warnings()
        .into_iter()
        .map(|w| w.replace("Book2", "Book"))
        .collect();
    check("L1093", &warned);
}

#[tokio::test]
async fn enum__test_enum_doesn_t_log_a_warning_if_no_clashes_detected() {
    let _cx = Cx::new(&[]).await;
    check("L1111", &warn::Book3::status_enum_warnings());
}

#[tokio::test]
async fn enum__test_enum_doesn_t_log_a_warning_if_opting_out_of_scopes() {
    let _cx = Cx::new(&[]).await;
    check("L1131", &warn::Book4::status_enum_warnings());
}
