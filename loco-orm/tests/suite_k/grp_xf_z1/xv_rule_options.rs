//! `length`, `range` and the options every rule takes (`allow_nil`, `allow_blank`, `on`,
//! `except_on`, `when`, `unless`), beside the rules or in a rule's own list, as in Rails.
#![allow(clippy::unwrap_used)]

use loco_orm::error::ErrorKind;
use loco_orm::prelude::*;
use loco_orm::validate::MessageData;

const LONGEST: i32 = 5;

fn limit(draft: &Draft<Post>) -> usize {
    draft.get(Post::extra).unwrap_or(2) as usize
}
fn shortest() -> i64 {
    1
}

#[model(table_name = "xv_posts")]
pub struct Post {
    pub id: Id<Post>,
    pub extra: Option<i32>,
    #[validate(length(maximum = LONGEST))]
    pub at_most: Option<String>,
    #[validate(length(maximum = 5, allow_nil = false))]
    pub at_most_given: Option<String>,
    #[validate(length(minimum = 0))]
    pub at_least: Option<String>,
    #[validate(length(within = 3..6, too_short = "short %{count}", too_long = "long %{count}"), allow_blank)]
    pub within: Option<String>,
    #[validate(length(is = 2, minimum = 3, wrong_length = "wrong"))]
    pub exact: Option<String>,
    #[validate(length(minimum = shortest, maximum = limit, message = |d, m: &MessageData| {
        format!("{} {:?}", m.attribute, d.get(Post::extra))
    }), allow_nil)]
    pub computed: Option<String>,
    #[validate(length(maximum = |d| d.get(Post::extra).unwrap_or(1)))]
    pub closure: Option<String>,
    #[validate(length(maximum = 5), allow_blank = false)]
    pub filled: Option<String>,
    #[validate(length(is = 4), allow_nil)]
    pub number: Option<i32>,
}

#[model(table_name = "xv_rated")]
pub struct Rated {
    pub id: Id<Rated>,
    #[validate(range(min = 1, max = 5))]
    pub stars: Option<i32>,
    #[validate(range(min = 1, allow_nil), presence(on = publish), absence(except_on = [publish, update]))]
    pub votes: Option<i32>,
    #[validate(presence(allow_nil = false, message = || "gone"), length(is = 1), allow_nil)]
    pub grade: Option<String>,
    #[validate(presence = false, length(is = 1, when = |d| d.get(Rated::stars) == Some(1)), unless = |_| false, allow_nil)]
    pub code: Option<String>,
}

fn post() -> Post {
    Post {
        id: Id::new(1),
        extra: None,
        at_most: None,
        at_most_given: Some(String::new()),
        at_least: Some(String::new()),
        within: None,
        exact: None,
        computed: None,
        closure: None,
        filled: Some("x".into()),
        number: None,
    }
}

fn text(s: &str) -> Option<String> {
    Some(s.to_owned())
}

fn failures(post: &Post) -> Vec<String> {
    post.valid_without_queries().unwrap_err().full_messages()
}

#[test]
fn length_reads_null_as_rails_does() {
    let wrong = "Exact wrong";
    let short = "Exact is too short (minimum is 3 characters)";
    // `is` and `minimum` refuse NULL, `maximum` alone takes it; both failures are reported.
    assert_eq!(failures(&post()), [wrong, short]);
    let missing = Post {
        at_most_given: None,
        at_least: None,
        filled: None,
        ..post()
    };
    assert_eq!(
        failures(&missing),
        [
            "At most given is too long (maximum is 5 characters)",
            "At least is too short (minimum is 0 characters)",
            wrong,
            short,
            "Filled is too short (minimum is 1 character)",
            "Filled is too long (maximum is 5 characters)",
        ]
    );
}

#[test]
fn length_bounds_and_texts() {
    let errors = |p: Post| {
        failures(&p)
            .into_iter()
            .filter(|m| !m.starts_with("Exact"))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        errors(Post {
            within: text("ab"),
            ..post()
        }),
        ["Within short 3"]
    );
    assert_eq!(
        errors(Post {
            within: text("abcdef"),
            ..post()
        }),
        ["Within long 5"]
    );
    assert!(errors(Post {
        within: text(" "),
        ..post()
    })
    .is_empty());
    assert_eq!(
        errors(Post {
            computed: text("abc"),
            ..post()
        }),
        ["Computed Computed None"]
    );
    assert!(errors(Post {
        computed: text("abc"),
        extra: Some(3),
        ..post()
    })
    .is_empty());
    assert_eq!(
        errors(Post {
            closure: text("ab"),
            ..post()
        }),
        ["Closure is too long (maximum is 1 character)"]
    );
    assert!(errors(Post {
        number: Some(1234),
        ..post()
    })
    .is_empty());
    assert_eq!(
        errors(Post {
            number: Some(123),
            ..post()
        })
        .len(),
        1
    );
}

#[test]
fn a_rule_overrides_the_options_beside_it() {
    let rated = Rated {
        id: Id::new(1),
        stars: Some(3),
        votes: None,
        grade: None,
        code: text("ab"),
    };
    // `grade` allows NULL for `length`, not for `presence`; `code` is checked for one star only.
    assert_eq!(
        rated.valid_without_queries().unwrap_err().full_messages(),
        ["Grade gone"]
    );
    let rated = Rated {
        stars: None,
        grade: text("a"),
        ..rated
    };
    assert_eq!(
        rated
            .valid_without_queries()
            .unwrap_err()
            .kinds_on(Rated::stars)
            .cloned()
            .collect::<Vec<_>>(),
        [ErrorKind::Blank]
    );
    let rated = Rated {
        stars: Some(1),
        ..rated
    };
    assert_eq!(
        rated.valid_without_queries().unwrap_err().attribute_names(),
        ["code"]
    );
}

#[test]
fn except_on_skips_its_contexts() {
    let rated = || Rated::new().set(Rated::stars, 2).set(Rated::grade, "a");
    assert_eq!(
        rated()
            .set(Rated::votes, 3)
            .validate()
            .unwrap_err()
            .attribute_names(),
        ["votes"]
    );
    assert!(rated()
        .set(Rated::votes, 3)
        .context(RatedContext::Publish)
        .validate()
        .is_ok());
    assert!(rated().context(RatedContext::Publish).validate().is_err());
    assert!(rated().validate().is_ok());
}
