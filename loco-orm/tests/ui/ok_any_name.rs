//! An app names its models, fields, relations and enum variants as it likes: generated code reads
//! the standard library and loco-orm by full path, and its own names never meet the user's.
#![allow(dead_code, non_camel_case_types)]

fn plain(_: &str) -> bool {
    true
}

/// Each name as a model with every macro applied to it or beside it, as an enum variant, a
/// subtype, a CTE and a row. The module holds the name, so it shadows the one of the prelude.
macro_rules! types {
    ($($module:ident $states:ident $name:ident)*) => {$(
        mod $module {
            use super::plain;

            #[::loco_orm::model(table_name = "wholes", timestamps, params, callbacks, to_param = title)]
            #[has_secure_password]
            #[has_many(parts: Part_, foreign_key = up_id, dependent = delete, nested(allow_destroy))]
            #[has_many(ends: End_, through = parts, source = ends)]
            #[has_many(notes: End_, as = about)]
            #[has_and_belongs_to_many(tags: Part_)]
            pub struct $name {
                pub id: ::loco_orm::Id<$name>,
                #[validate(presence, uniqueness, length(maximum = 5), format(with = plain))]
                pub title: ::std::string::String,
                #[encrypts(deterministic)]
                #[validate(length(maximum = 5))]
                pub mail: ::std::string::String,
                #[transient]
                pub note: ::std::string::String,
                #[soft_delete]
                pub gone_at: ::std::option::Option<::loco_orm::Timestamp>,
                #[lock_version]
                pub lock_version: i32,
                pub state: $states,
            }
            impl ::loco_orm::Callbacks for $name {}

            #[::loco_orm::scopes]
            impl $name {
                #[scope]
                pub fn live(q: ::loco_orm::Query<$name>) -> ::loco_orm::Query<$name> {
                    q
                }
            }

            #[::loco_orm::db_enum(text)]
            #[derive(::serde::Serialize, ::serde::Deserialize)]
            pub enum $states { $name, Last_ }

            #[::loco_orm::model(table_name = "parts", params)]
            #[belongs_to(up: $name, touch)]
            #[has_many(ends: End_, foreign_key = part_id)]
            pub struct Part_ {
                pub id: ::loco_orm::Id<Part_>,
            }

            #[::loco_orm::model(table_name = "ends")]
            #[belongs_to(part: Part_)]
            pub struct End_ {
                pub id: ::loco_orm::Id<End_>,
                #[polymorphic($name)]
                pub about: ::std::option::Option<About_>,
            }

            #[::loco_orm::projection($name)]
            pub struct Line_ {
                pub title: ::std::string::String,
            }

            ::loco_orm::alias!(pub Other_ = $name as "others");
        }
    )*};
}

types! {
    m_a AState A m_e EState E m_s SState S m_t TState T m_v VState V m_result ResultState Result
    m_option OptionState Option m_string StringState String m_some SomeState Some
    m_error ErrorState Error m_query QueryState Query m_match MatchState Match
}

/// Each name as a subtype and its kind, as a CTE and as a row.
macro_rules! subtypes {
    ($($module:ident $name:ident)*) => {$(
        mod $module {
            #[::loco_orm::model(table_name = "bases", sti(column = kind))]
            pub struct Base_ {
                pub id: ::loco_orm::Id<Base_>,
                pub kind: ::std::option::Option<Kind_>,
            }
            #[::loco_orm::db_enum(text)]
            pub enum Kind_ { #[stored("Base")] Base_, $name }
            #[::loco_orm::model(table_name = "bases", sti(column = kind, kinds = [Kind_::$name]))]
            pub struct $name {
                pub id: ::loco_orm::Id<$name>,
                pub kind: Kind_,
            }
            #[::loco_orm::sti_enum(base = Base_, kind = Kind_, column = kind)]
            pub enum Any_ { #[base] Base_(Base_), $name($name) }

            mod cte_ {
                #[::loco_orm::cte]
                pub struct $name { pub n: i64 }
            }
            mod row_ {
                #[derive(::loco_orm::Row)]
                pub struct $name { pub n: i64 }
            }
        }
    )*};
}

subtypes! {
    s_a A s_e E s_h H s_s S s_t T s_v V s_result Result s_option Option s_string String
    s_some Some s_error Error s_query Query s_model Model s_row Row
}

/// Each word as a field, a column of every kind of struct, a relation and a polymorphic reference.
macro_rules! words {
    ($($module:ident $word:ident)*) => {$(
        mod $module {
            use super::plain;

            #[::loco_orm::model(table_name = "tops", params, callbacks)]
            #[has_many(parts: Part, foreign_key = up_id, nested(allow_destroy))]
            pub struct Top {
                pub id: ::loco_orm::Id<Top>,
                #[encrypts(deterministic)]
                #[validate(presence, uniqueness, length(maximum = 9), format(with = plain))]
                pub $word: ::std::string::String,
            }
            impl ::loco_orm::Callbacks for Top {}

            #[::loco_orm::model(table_name = "parts", params)]
            #[belongs_to(up: Top, optional)]
            #[has_and_belongs_to_many($word: Top)]
            pub struct Part {
                pub id: ::loco_orm::Id<Part>,
            }

            #[::loco_orm::model(table_name = "refs")]
            pub struct Ref {
                pub id: ::loco_orm::Id<Ref>,
                #[polymorphic(Top, Part)]
                pub $word: ::std::option::Option<RefKey>,
            }

            #[::loco_orm::model(table_name = "numbers")]
            pub struct Number {
                pub id: ::loco_orm::Id<Number>,
                #[validate(numericality(less_than = 3))]
                pub $word: i64,
            }

            #[::loco_orm::projection(Number)]
            pub struct Line {
                pub $word: i64,
            }
            #[derive(::loco_orm::Row)]
            pub struct Raw {
                pub $word: i64,
            }
            #[::loco_orm::cte]
            pub struct Cte {
                pub $word: i64,
            }
        }
    )*};
}

words! {
    w_on on w_db db w_self_ self_ w_value value w_id_ id_ w_row row w_out out w_changes changes
    w_draft draft w_errors errors w_name name w_model model w_table table w_column column
    w_index index w_field field w_result result w_some some w_ok ok w_f f w_s s w_e e w_x x
    w_record record w_with with w_set set w_clone clone w_default default w_core core w_std std
}

fn main() {}
