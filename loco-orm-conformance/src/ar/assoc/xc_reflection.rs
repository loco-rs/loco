//! Unit XC (D2227, D4106): models of `reflection_test.rb`'s module-nested class names. Rails resolves a `class_name:` string to a
//! constant (`MyApplication::Business::Company`, a same-named `User` in `Admin` / `Nested` / the top level); here the target is a
//! type, and `RelationInfo::target_path` is the module path the compiler resolved.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `User` (top level): the class `Admin::User`'s `has_one :user` finds.
#[model(table_name = "users")]
pub struct User {
    pub id: Id<User>,
    pub name: Option<String>,
}

pub mod my_application {
    pub mod business {
        use loco_orm::prelude::*;

        #[model(table_name = "companies")]
        pub struct Company {
            pub id: Id<Company>,
            pub name: Option<String>,
        }

        #[model(table_name = "companies")]
        pub struct Client {
            pub id: Id<Client>,
            pub name: Option<String>,
            pub client_of: Option<i64>,
        }

        /// `has_many :clients_of_firm, foreign_key: "client_of", class_name: "Client"`.
        #[model(table_name = "companies")]
        #[has_many(clients_of_firm: Client, foreign_key = client_of)]
        pub struct Firm {
            pub id: Id<Firm>,
            pub name: Option<String>,
        }
    }

    pub mod billing {
        use loco_orm::prelude::*;

        #[model(table_name = "companies")]
        pub struct Firm {
            pub id: Id<Firm>,
            pub name: Option<String>,
        }

        pub mod nested {
            use loco_orm::prelude::*;

            #[model(table_name = "companies")]
            pub struct Firm {
                pub id: Id<Firm>,
                pub name: Option<String>,
            }
        }

        /// Five `belongs_to` over `firm_id`, to three models called `Firm`: the key is text, which reads as
        /// the id of any of them.
        #[model(table_name = "accounts")]
        #[belongs_to(firm: super::business::Firm, foreign_key = firm_id)]
        #[belongs_to(qualified_billing_firm: crate::ar::assoc::xc_reflection::my_application::billing::Firm, foreign_key = firm_id)]
        #[belongs_to(unqualified_billing_firm: Firm, foreign_key = firm_id)]
        #[belongs_to(nested_qualified_billing_firm: crate::ar::assoc::xc_reflection::my_application::billing::nested::Firm, foreign_key = firm_id)]
        #[belongs_to(nested_unqualified_billing_firm: nested::Firm, foreign_key = firm_id)]
        pub struct Account {
            pub id: Id<Account>,
            pub firm_id: Option<String>,
        }
    }
}

#[model(table_name = "customers")]
#[has_many(companies: my_application::business::Company, foreign_key = id)]
pub struct Customer {
    pub id: Id<Customer>,
    pub name: Option<String>,
}

pub mod admin {
    use loco_orm::prelude::*;

    /// `Admin::User`: `has_one :user` reads the top-level `User` (`has_one`, no `class_name`).
    #[model(table_name = "users")]
    #[has_one(user: crate::ar::assoc::xc_reflection::User, foreign_key = id)]
    #[has_one(nested_user: crate::ar::assoc::xc_reflection::nested::User, foreign_key = id)]
    pub struct User {
        pub id: Id<User>,
        pub name: Option<String>,
    }
}

pub mod nested {
    use loco_orm::prelude::*;

    #[model(table_name = "users")]
    pub struct User {
        pub id: Id<User>,
        pub name: Option<String>,
    }

    /// `Nested::NestedUser`: `has_many :nested_users` reads its own module's class.
    #[model(table_name = "users")]
    #[has_many(nested_users: NestedUser, foreign_key = id)]
    pub struct NestedUser {
        pub id: Id<NestedUser>,
        pub name: Option<String>,
    }

    /// `Nested::Child`: `has_many :children` reads its own module's class.
    #[model(table_name = "users")]
    #[has_many(children: Child, foreign_key = id)]
    pub struct Child {
        pub id: Id<Child>,
        pub name: Option<String>,
    }
}
