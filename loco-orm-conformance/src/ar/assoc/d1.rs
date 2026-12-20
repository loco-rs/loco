//! Models for unit D1 (default scope): the `developers` table under the default scopes of
//! `models/developer.rb` (D109). A default scope is a typed `fn(Query<Self>) -> Query<Self>`
//! named in `#[model(default_scope = f)]`; `default_scope_all_queries = f` is Rails'
//! `all_queries: true`.

use loco_orm::prelude::*;

macro_rules! developer {
    ($(#[$m:meta])* $name:ident) => {
        #[allow(clippy::too_long_first_doc_paragraph, reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation")]
        $(#[$m])*
        pub struct $name {
            pub id: Id<$name>,
            pub name: Option<String>,
            pub first_name: Option<String>,
            #[column(default)]
            pub salary: Option<i32>,
            pub firm_id: Option<i64>,
            pub mentor_id: Option<i32>,
            pub legacy_created_at: Option<NaiveDateTime>,
            pub legacy_updated_at: Option<NaiveDateTime>,
            pub legacy_created_on: Option<NaiveDateTime>,
            pub legacy_updated_on: Option<NaiveDateTime>,
        }
        crate::ser_model!($name);
    };
}

developer! {
    /// `DeveloperOrderedBySalary`: `default_scope { order("salary DESC") }`.
    #[model(table_name = "developers", default_scope = by_salary)]
    BySalary
}
fn by_salary(q: Query<BySalary>) -> Query<BySalary> {
    q.order(BySalary::salary.desc())
}
impl BySalary {
    /// `scope :by_name, -> { order("name DESC") }`.
    #[must_use]
    pub fn by_name() -> Query<Self> {
        Self::query().order(Self::name.desc())
    }
}

developer! {
    /// `DeveloperCalledDavid` and the lambda / block / callable / class-method variants:
    /// every spelling of `where(name: "David")` is one typed function.
    #[model(table_name = "developers", default_scope = david)]
    CalledDavid
}
fn david(q: Query<CalledDavid>) -> Query<CalledDavid> {
    q.filter(CalledDavid::name.eq("David"))
}

developer! {
    /// `LazyBlockReferencingScopeDeveloperCalledDavid`: `default_scope { david }`, where
    /// `david` is a named scope (a function on the model).
    #[model(table_name = "developers", default_scope = via_named_scope)]
    ViaNamedScope
}
impl ViaNamedScope {
    /// `scope :david, -> { where(name: "David") }`.
    #[must_use]
    pub fn david(q: Query<Self>) -> Query<Self> {
        q.filter(Self::name.eq("David"))
    }
}
fn via_named_scope(q: Query<ViaNamedScope>) -> Query<ViaNamedScope> {
    ViaNamedScope::david(q)
}

developer! {
    /// `DeveloperCalledJamis`: `default_scope { where(name: "Jamis") }`.
    #[model(table_name = "developers", default_scope = jamis)]
    CalledJamis
}
fn jamis(q: Query<CalledJamis>) -> Query<CalledJamis> {
    q.filter(CalledJamis::name.eq("Jamis"))
}

developer! {
    /// `InheritedPoorDeveloperCalledJamis` and `MultiplePoorDeveloperCalledJamis`: two
    /// default scopes, applied in the order written.
    #[model(table_name = "developers", default_scope = poor_jamis_name, default_scope = poor_jamis_salary)]
    PoorJamis
}
fn poor_jamis_name(q: Query<PoorJamis>) -> Query<PoorJamis> {
    q.filter(PoorJamis::name.eq("Jamis"))
}
fn poor_jamis_salary(q: Query<PoorJamis>) -> Query<PoorJamis> {
    q.filter(PoorJamis::salary.eq(50_000))
}

developer! {
    /// `DeveloperwithDefaultMentorScopeNot`: `default_scope -> { where(mentor_id: 1) }`.
    #[model(table_name = "developers", default_scope = mentor_one)]
    MentorScoped
}
fn mentor_one(q: Query<MentorScoped>) -> Query<MentorScoped> {
    q.filter(MentorScoped::mentor_id.eq(1))
}

developer! {
    /// `DeveloperWithDefaultMentorScopeAllQueries`: the same scope with `all_queries: true`.
    #[model(table_name = "developers", default_scope_all_queries = mentor_one_all)]
    MentorAllQueries
}
fn mentor_one_all(q: Query<MentorAllQueries>) -> Query<MentorAllQueries> {
    q.filter(MentorAllQueries::mentor_id.eq(1))
}

developer! {
    /// `DeveloperWithDefaultNilableFirmScopeAllQueries`: the scope is `nil` (no `firm_id`),
    /// so it adds nothing.
    #[model(table_name = "developers", default_scope_all_queries = nilable_firm)]
    NilableFirm
}
const fn nilable_firm(q: Query<NilableFirm>) -> Query<NilableFirm> {
    q
}

developer! {
    /// `DeveloperWithIncludedMentorDefaultScopeNotAllQueriesAndDefaultScopeFirmWithAllQueries`.
    #[model(table_name = "developers", default_scope = mixed_mentor, default_scope_all_queries = mixed_firm)]
    MixedScopes
}
fn mixed_mentor(q: Query<MixedScopes>) -> Query<MixedScopes> {
    q.filter(MixedScopes::mentor_id.eq(1))
}
fn mixed_firm(q: Query<MixedScopes>) -> Query<MixedScopes> {
    q.filter(MixedScopes::firm_id.eq(10))
}

developer! {
    /// `DeveloperCalledDavid` (`default_scope { where("name = 'David'") }`): a string
    /// condition gives a new row no default. `like` is the typed condition that is not an
    /// equality, so a created row keeps a null `name`.
    #[model(table_name = "developers", default_scope = david_like)]
    CalledDavidCond
}
fn david_like(q: Query<CalledDavidCond>) -> Query<CalledDavidCond> {
    q.filter(CalledDavidCond::name.like("David"))
}
