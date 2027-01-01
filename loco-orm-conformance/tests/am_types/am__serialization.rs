//! `serialization_test.rb`.
//!
//! A loaded relation is a key of the record's JSON. These models have no table, so [`Loaded`] stands
//! for a record with its relations loaded; what is included is chosen by `include`, as in Rails.

use loco_orm::{Serializable, Spec};
use loco_orm_conformance::prelude::*;

fn first_id() -> Id<User> {
    Id::new(1)
}

/// Rails' `SerializationTest::User`. `id` and `friend_of` only join the relations.
#[derive(serde::Serialize, serde::Deserialize)]
#[model(table_name = "users")]
#[has_one(address: Address, foreign_key = resident)]
#[has_many(friends: User, foreign_key = friend_of)]
pub struct User {
    #[serde(skip, default = "first_id")]
    pub id: Id<User>,
    pub name: Option<String>,
    pub email: Option<String>,
    pub gender: Option<String>,
    #[serde(skip)]
    pub friend_of: Option<Id<User>>,
}

/// Rails' `SerializationTest::Address`. `resident` only joins it to its user.
#[derive(serde::Serialize, serde::Deserialize)]
#[model(primary_key = none)]
pub struct Address {
    pub street: Option<String>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub zip: Option<i32>,
    #[serde(skip)]
    pub resident: Option<Id<User>>,
}

/// A user with the relations that were loaded.
#[derive(serde::Serialize)]
struct Loaded {
    #[serde(flatten)]
    user: User,
    #[serde(skip_serializing_if = "Option::is_none")]
    address: Option<Address>,
    #[serde(skip_serializing_if = "Option::is_none")]
    friends: Option<Vec<Self>>,
}

fn person(name: &str, email: &str, gender: &str) -> User {
    User {
        id: first_id(),
        name: Some(name.into()),
        email: Some(email.into()),
        gender: Some(gender.into()),
        friend_of: None,
    }
}

const fn alone(user: User) -> Loaded {
    Loaded {
        user,
        address: None,
        friends: None,
    }
}

/// Rails' `setup`, without relations.
fn david() -> User {
    person("David", "david@example.com", "male")
}

fn address() -> Address {
    Address {
        street: Some("123 Lane".into()),
        city: Some("Springfield".into()),
        state: Some("CA".into()),
        zip: Some(11111),
        resident: None,
    }
}

fn friends() -> Vec<Loaded> {
    vec![
        alone(person("Joe", "joe@example.com", "male")),
        alone(person("Sue", "sue@example.com", "female")),
    ]
}

fn with_address() -> Loaded {
    Loaded {
        address: Some(address()),
        ..alone(david())
    }
}

fn with_friends(friends: Vec<Loaded>) -> Loaded {
    Loaded {
        friends: Some(friends),
        ..alone(david())
    }
}

/// Rails' `setup`, with every relation.
fn with_all() -> Loaded {
    Loaded {
        address: Some(address()),
        ..with_friends(friends())
    }
}

fn user(loaded: &Loaded) -> Serializable<'_, Loaded, User> {
    Serializable::of(loaded)
}

/// `user.serializable_hash(options)`.
fn hash<T: serde::Serialize, M: Model>(record: &Serializable<'_, T, M>) -> serde_json::Value {
    record.serializable_hash().unwrap().into()
}

fn foo(_: &User) -> &'static str {
    "i_am_foo"
}

/// Rails answers `bar` with `method_missing`.
fn bar(_: &User) -> &'static str {
    "i_am_bar"
}

#[tokio::test]
async fn am__serialization__test_method_serializable_hash_should_work() {
    let _cx = Cx::active_model().await;
    check("L57", &hash(&Serializable::new(&david())));
}

#[tokio::test]
async fn am__serialization__test_method_serializable_hash_should_work_with_only_option() {
    let _cx = Cx::active_model().await;
    check("L62", &hash(&Serializable::new(&david()).only(User::name)));
}

#[tokio::test]
async fn am__serialization__test_method_serializable_hash_should_work_with_only_option_with_order_of_given_keys(
) {
    let _cx = Cx::active_model().await;
    let user = david();
    let hash = Serializable::new(&user)
        .only(User::name)
        .only(User::email)
        .serializable_hash()
        .unwrap();
    check("L67", &hash.keys().cloned().collect::<Vec<_>>());
}

#[tokio::test]
async fn am__serialization__test_method_serializable_hash_should_work_with_except_option() {
    let _cx = Cx::active_model().await;
    check(
        "L72",
        &hash(&Serializable::new(&david()).except(User::name)),
    );
}

#[tokio::test]
async fn am__serialization__test_method_serializable_hash_should_work_with_methods_option() {
    let _cx = Cx::active_model().await;
    check(
        "L77",
        &hash(
            &Serializable::new(&david())
                .computed("foo", foo)
                .computed("bar", bar),
        ),
    );
}

#[tokio::test]
async fn am__serialization__test_method_serializable_hash_should_work_with_only_and_methods() {
    let _cx = Cx::active_model().await;
    check(
        "L82",
        &hash(
            &Serializable::new(&david())
                .no_columns()
                .computed("foo", foo)
                .computed("bar", bar),
        ),
    );
}

#[tokio::test]
async fn am__serialization__test_method_serializable_hash_should_work_with_except_and_methods() {
    let _cx = Cx::active_model().await;
    check(
        "L87",
        &hash(
            &Serializable::new(&david())
                .except(User::name)
                .except(User::email)
                .computed("foo", foo)
                .computed("bar", bar),
        ),
    );
}

/// A user whose every attribute is written by its own rule, as Rails' overridden
/// `read_attribute_for_serialization` does.
#[derive(serde::Serialize, serde::Deserialize)]
#[model(primary_key = none)]
pub struct Jon {
    #[serde(serialize_with = "jon")]
    pub name: Option<String>,
    #[serde(serialize_with = "jon")]
    pub email: Option<String>,
}

#[allow(clippy::ref_option, reason = "the signature serde calls")]
fn jon<S: serde::Serializer>(_: &Option<String>, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str("Jon")
}

#[tokio::test]
async fn am__serialization__test_should_use_read_attribute_for_serialization() {
    let _cx = Cx::active_model().await;
    let user = Jon {
        name: Some("David".into()),
        email: Some("david@example.com".into()),
    };
    check("L100", &hash(&Serializable::new(&user).only(Jon::name)));
}

#[tokio::test]
async fn am__serialization__test_include_option_with_singular_association() {
    let _cx = Cx::active_model().await;
    // The friends are loaded too, as in Rails' `setup`, and stay out: only what is included is written.
    let record = with_all();
    check(
        "L106",
        &hash(&user(&record).include(User::address, Spec::new())),
    );
}

#[tokio::test]
async fn am__serialization__test_include_option_with_plural_association() {
    let _cx = Cx::active_model().await;
    let record = with_friends(friends());
    check(
        "L113",
        &hash(&user(&record).include(User::friends, Spec::new())),
    );
}

#[tokio::test]
async fn am__serialization__test_include_option_with_empty_association() {
    let _cx = Cx::active_model().await;
    let record = with_friends(Vec::new());
    check(
        "L119",
        &hash(&user(&record).include(User::friends, Spec::new())),
    );
}

/// A list type of the application's own, which Rails reads through `to_ary`.
#[derive(serde::Serialize)]
#[serde(transparent)]
struct FriendList {
    friends: Vec<Loaded>,
}

#[derive(serde::Serialize)]
struct Listed {
    #[serde(flatten)]
    user: User,
    friends: FriendList,
}

#[tokio::test]
async fn am__serialization__test_include_option_with_ary() {
    let _cx = Cx::active_model().await;
    let record = Listed {
        user: david(),
        friends: FriendList { friends: friends() },
    };
    let record = Serializable::<_, User>::of(&record).include(User::friends, Spec::new());
    check("L137", &hash(&record));
}

#[tokio::test]
async fn am__serialization__test_multiple_includes() {
    let _cx = Cx::active_model().await;
    let record = with_all();
    check(
        "L145",
        &hash(
            &user(&record)
                .include(User::address, Spec::new())
                .include(User::friends, Spec::new()),
        ),
    );
}

#[tokio::test]
async fn am__serialization__test_include_with_options() {
    let _cx = Cx::active_model().await;
    let record = with_address();
    check(
        "L151",
        &hash(&user(&record).include(User::address, Spec::new().only(Address::street))),
    );
}

#[tokio::test]
async fn am__serialization__test_nested_include() {
    let _cx = Cx::active_model().await;
    let mut friends = friends();
    friends[0].friends = Some(vec![alone(david())]);
    friends[1].friends = Some(Vec::new());
    let record = with_friends(friends);
    let nested = Spec::new().include(User::friends, Spec::new());
    check("L160", &hash(&user(&record).include(User::friends, nested)));
}

#[tokio::test]
async fn am__serialization__test_only_include() {
    let _cx = Cx::active_model().await;
    let record = with_friends(friends());
    check(
        "L165",
        &hash(
            &user(&record)
                .only(User::name)
                .include(User::friends, Spec::new().only(User::name)),
        ),
    );
}

#[tokio::test]
async fn am__serialization__test_except_include() {
    let _cx = Cx::active_model().await;
    let record = with_friends(friends());
    check(
        "L172",
        &hash(
            &user(&record)
                .except(User::gender)
                .include(User::friends, Spec::new().except(User::gender)),
        ),
    );
}

#[tokio::test]
async fn am__serialization__test_multiple_includes_with_options() {
    let _cx = Cx::active_model().await;
    let record = with_all();
    check(
        "L180",
        &hash(
            &user(&record)
                .include(User::address, Spec::new().only(Address::street))
                .include(User::friends, Spec::new()),
        ),
    );
}

#[tokio::test]
async fn am__serialization__test_all_includes_with_options() {
    let _cx = Cx::active_model().await;
    let record = with_all();
    check(
        "L187",
        &hash(
            &user(&record)
                .include(User::address, Spec::new().only(Address::street))
                .include(User::friends, Spec::new().only(User::name)),
        ),
    );
}
