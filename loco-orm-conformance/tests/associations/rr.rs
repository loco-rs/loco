//! Unit RR (D219): the readonly rows of the association files (`inner_join_association_test.rb`,
//! `belongs_to_associations_test.rb`, `has_one_associations_test.rb`,
//! `has_and_belongs_to_many_associations_test.rb`, `eager_test.rb`).
//!
//! A test's id is its function name, so the rows of several Rails files live in this module.
use loco_orm_conformance::ar::ht::{HtPost, HtTag};
use loco_orm_conformance::ar::rr::ReadonlyP;
use loco_orm_conformance::ar::rr::{RrAuthor, RrClient, RrFirm, RrPost, RrProject};
use loco_orm_conformance::fixtures::companies;
use loco_orm_conformance::prelude::*;

const HABTM: &[&str] = &[
    "accounts",
    "companies",
    "categories",
    "posts",
    "categories_posts",
    "developers",
    "projects",
    "developers_projects",
    "parrots",
    "pirates",
    "parrots_pirates",
    "treasures",
    "price_estimates",
    "tags",
    "taggings",
    "computers",
];

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_scoped_find_on_through_association_doesnt_return_read_only_records(
) {
    let cx = Cx::new(HABTM).await;
    let tx = cx.tx().await;
    // `tag = Post.find(1).tags.find_by_name("General")`: a row of a through association is a plain
    // row, so it can be saved.
    let post = HtPost::find(Id::new(1)).on(&tx).await.unwrap();
    let tag = post
        .related(HtPost::tags)
        .find_by(HtTag::name.eq("General"))
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // `assert_nothing_raised { tag.save! }`: the update goes through, and the row it returns is the
    // tag that was found.
    let found = tag.name.clone();
    let saved = tag.change().update().on(&tx).await.unwrap();
    check(
        "L788",
        &(saved.name == found && saved.name.as_deref() == Some("General")),
    );
}

const EAGER: &[&str] = &[
    "posts",
    "comments",
    "authors",
    "author_addresses",
    "categories",
    "companies",
    "accounts",
    "tags",
    "taggings",
    "people",
    "readers",
    "categorizations",
    "owners",
    "pets",
    "jobs",
    "references",
    "developers",
    "projects",
    "developers_projects",
    "members",
    "memberships",
    "clubs",
    "subscribers",
    "subscriptions",
    "books",
];

#[tokio::test]
async fn associations__belongs_to_associations__test_cant_save_readonly_association() {
    let cx = Cx::new(EAGER).await;
    let tx = cx.tx().await;
    // `companies(:first_client).readonly_firm`: a write through it does not compile
    // (`loco-orm/tests/ui/rr_readonly_relation.rs`); the row it reads is readonly.
    let client = RrClient::query()
        .filter(RrClient::id.eq(Id::new(companies::FIRST_CLIENT)))
        .includes(RrClient::readonly_firm)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    loco_orm_conformance::oracle::unchecked(
        "L1090",
        &["assert_raises"],
        "a readonly relation answers a `Readonly` row, which has no write method",
    );
    check(
        "L1091",
        &client.readonly_firm().is_some_and(ReadonlyP::readonly_p),
    );
}

#[tokio::test]
async fn associations__has_one_associations__test_cant_save_readonly_association() {
    let cx = Cx::new(EAGER).await;
    let tx = cx.tx().await;
    loco_orm_conformance::oracle::unchecked(
        "L536",
        &["assert_raises"],
        "a save of the row of a readonly relation does not compile (`loco-orm/tests/ui/rr_readonly_change.rs`)",
    );
    let firm = RrFirm::query()
        .filter(RrFirm::id.eq(Id::new(companies::FIRST_FIRM)))
        .includes(RrFirm::readonly_account)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L537",
        &firm.readonly_account().is_some_and(ReadonlyP::readonly_p),
    );
}

loco_orm::alias!(
    /// The second read of `accounts` beside `Firm#accounts`.
    pub ReadonlyAccountsCompanies = loco_orm_conformance::ar::assoc::Account as "readonly_accounts_companies"
);

#[tokio::test]
async fn associations__eager__test_loading_associations_dont_leak_instance_state() {
    let cx = Cx::new(EAGER).await;
    let tx = cx.tx().await;

    let preloaded = RrFirm::query()
        .includes(RrFirm::readonly_account)
        .includes(RrFirm::accounts)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let eager = RrFirm::query()
        .eager_load_as::<ReadonlyAccountsCompanies, _, _>(RrFirm::readonly_account)
        .eager_load(RrFirm::accounts)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    for (at, firm) in [(0, preloaded), (1, eager)] {
        check(&format!("L171#{at}"), &*firm);
        check(&format!("L173#{at}"), &firm.readonly_account().is_some());
        check(&format!("L174#{at}"), &!firm.accounts().is_empty());
        check(
            &format!("L176#{at}"),
            &firm.readonly_account().map(|account| wide(account.ser())),
        );
        check(
            &format!("L177#{at}"),
            &serde_json::json!({
                "__relation": "Account",
                "records": firm.accounts().iter().map(|account| wide(account.ser())).collect::<Vec<_>>(),
            }),
        );
        check(
            &format!("L179#{at}"),
            &firm.readonly_account().is_some_and(ReadonlyP::readonly_p),
        );
        check(
            &format!("L180#{at}"),
            &!firm.accounts().iter().any(ReadonlyP::readonly_p),
        );
    }
}

#[tokio::test]
async fn associations__eager__test_preloading_readonly_association() {
    let cx = Cx::new(EAGER).await;
    let tx = cx.tx().await;
    // has-one: `Firm.where(id: "1").preload(:readonly_account).first!`
    let firm = RrFirm::query()
        .filter(RrFirm::id.eq(Id::new(1)))
        .includes(RrFirm::readonly_account)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1566",
        &firm.readonly_account().is_some_and(ReadonlyP::readonly_p),
    );
    // has_and_belongs_to_many: `Project.where(id: "2").preload(:readonly_developers).first!`
    let project = RrProject::query()
        .filter(RrProject::id.eq(Id::new(2)))
        .includes(RrProject::readonly_developers)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1570",
        &project
            .readonly_developers()
            .first()
            .is_some_and(ReadonlyP::readonly_p),
    );
    // has-many :through: `Author.where(id: "1").preload(:readonly_comments).first!`
    let david = RrAuthor::query()
        .filter(RrAuthor::id.eq(Id::new(1)))
        .includes(RrAuthor::readonly_comments)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1574",
        &david
            .readonly_comments()
            .first()
            .is_some_and(ReadonlyP::readonly_p),
    );
}

#[tokio::test]
async fn associations__eager__test_eager_loading_readonly_association() {
    let cx = Cx::new(EAGER).await;
    let tx = cx.tx().await;
    let firm = RrFirm::query()
        .filter(RrFirm::id.eq(Id::new(1)))
        .eager_load(RrFirm::readonly_account)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1598",
        &firm.readonly_account().is_some_and(ReadonlyP::readonly_p),
    );
    let project = RrProject::query()
        .filter(RrProject::id.eq(Id::new(2)))
        .eager_load(RrProject::readonly_developers)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1602",
        &project
            .readonly_developers()
            .first()
            .is_some_and(ReadonlyP::readonly_p),
    );
    let david = RrAuthor::query()
        .filter(RrAuthor::id.eq(Id::new(1)))
        .eager_load(RrAuthor::readonly_comments)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1606",
        &david
            .readonly_comments()
            .first()
            .is_some_and(ReadonlyP::readonly_p),
    );
    let post = RrPost::query()
        .filter(RrPost::id.eq(Id::new(1)))
        .eager_load(RrPost::readonly_author)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1610",
        &post.readonly_author().is_some_and(ReadonlyP::readonly_p),
    );
}

/// `accounts` has a 63/64-character column the model leaves out (`ar::assoc::Account`); Rails reads
/// it as NULL.
fn wide(mut record: serde_json::Value) -> serde_json::Value {
    // SQLite spells the column with 64 characters, PostgreSQL truncates it to 63.
    let width = if loco_orm_conformance::oracle::Dialect::current()
        == loco_orm_conformance::oracle::Dialect::Sqlite
    {
        64
    } else {
        63
    };
    record["attributes"]["a".repeat(width)] = serde_json::Value::Null;
    record
}

#[tokio::test]
async fn associations__eager__test_eager_loading_non_readonly_association() {
    let cx = Cx::new(EAGER).await;
    let tx = cx.tx().await;
    let firm = RrFirm::query()
        .filter(RrFirm::id.eq(Id::new(1)))
        .eager_load(RrFirm::account)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1580",
        &!firm.account().expect("it is loaded").readonly_p(),
    );
    let project = RrProject::query()
        .filter(RrProject::id.eq(Id::new(2)))
        .eager_load(RrProject::developers)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1584",
        &!project
            .developers()
            .first()
            .expect("it is loaded")
            .readonly_p(),
    );
    let david = RrAuthor::query()
        .filter(RrAuthor::id.eq(Id::new(1)))
        .eager_load(RrAuthor::comments)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1588",
        &!david.comments().first().expect("it is loaded").readonly_p(),
    );
    let post = RrPost::query()
        .filter(RrPost::id.eq(Id::new(1)))
        .eager_load(RrPost::author)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L1592", &!post.author().expect("it is loaded").readonly_p());
}
