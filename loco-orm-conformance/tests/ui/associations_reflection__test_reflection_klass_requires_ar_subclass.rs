// reflection_test.rb:177 `reflect_on_association(rel).klass` raises `ArgumentError` (the class is not an
// `ActiveRecord::Base`) for a `has_one` and for a `has_many through`, with and without `class_name`. The target of a
// relation is a model: a type that is not a `#[model]` does not satisfy the bound. The target is always named, so
// both spellings are one here.

use loco_orm::prelude::*;

pub struct AccountInvalid;

pub struct InfoInvalid;

#[model(table_name = "user_infos")]
#[belongs_to(info_invalid: InfoInvalid, foreign_key = info_invalid_id)]
pub struct UserInfoInvalid {
    pub id: Id<UserInfoInvalid>,
    pub user_id: Option<i64>,
    pub info_invalid_id: Option<i64>,
}

#[model(table_name = "users")]
#[has_one(account_invalid: AccountInvalid, foreign_key = user_id)]
#[has_many(user_info_invalid: UserInfoInvalid, foreign_key = user_id)]
#[has_many(info_invalids: InfoInvalid, through = user_info_invalid, source = info_invalid)]
pub struct User {
    pub id: Id<User>,
}

fn main() {}
