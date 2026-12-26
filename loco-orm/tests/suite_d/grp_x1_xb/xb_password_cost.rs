//! `#[has_secure_password]` in memory: when the digest is written, its cost, and its salt.
#![allow(clippy::unwrap_used)]

use loco_orm::password;
use loco_orm::prelude::*;

#[model(table_name = "xb_password_users")]
#[has_secure_password]
pub struct Member {
    pub id: Id<Member>,
    pub password_digest: Option<String>,
}

fn member(digest: Option<&str>) -> Member {
    Member {
        id: Id::new(1),
        password_digest: digest.map(str::to_owned),
        password: Default::default(),
        password_confirmation: Default::default(),
        password_challenge: Default::default(),
    }
}

/// The digest a new password gives a member.
fn digest_of(plain: &str) -> String {
    let member = member(None);
    let change = member.change().set(Member::password, plain);
    change.attribute(Member::password_digest).unwrap()
}

// The cost is process-wide, so one test walks through it.
#[test]
fn the_cost_follows_the_engine_and_the_lowest_one() {
    password::set_cost(5);
    assert_eq!(password::cost(), 5);
    let digest = digest_of("secret");
    assert_eq!(&digest[4..6], "05");
    password::set_min_cost(true);
    assert!(password::min_cost());
    assert_eq!(&digest_of("secret")[4..6], "04");
    password::set_min_cost(false);
    password::set_cost(1);
    assert_eq!(password::cost(), password::MIN_COST);

    let member = member(Some(&digest));
    assert!(member.authenticate("secret") && member.authenticate_password("secret"));
    assert_eq!(member.password_salt().unwrap(), digest[..29]);
    assert_eq!(member.password_reset_token_expires_in().as_secs(), 900);
}

#[test]
fn a_blank_digest_has_no_salt_and_lets_nobody_in() {
    for blank in [None, Some(""), Some("  ")] {
        let member = member(blank);
        assert_eq!(member.password_salt(), None);
        assert!(!member.authenticate(""));
    }
}
