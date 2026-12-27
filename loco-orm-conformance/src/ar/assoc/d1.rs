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
impl CalledJamis {
    /// `scope :david, -> { where(name: "David") }`.
    #[must_use]
    pub fn david() -> Query<Self> {
        Self::filter(Self::name.eq("David"))
    }

    /// `scope :david2, -> { unscoped.where(name: "David") }`.
    #[must_use]
    pub fn david2() -> Query<Self> {
        Self::unscoped().filter(Self::name.eq("David"))
    }
}

/// The scopes the "poor Jamis" models share: `default_scope { where(name: "Jamis") }` of the parent class and
/// `default_scope { where(salary: 50000) }`, which one of them takes from a module.
macro_rules! poor_jamis {
    ($name:ident, $jamis:ident, $poor:ident) => {
        fn $jamis(q: Query<$name>) -> Query<$name> {
            q.filter($name::name.eq("Jamis"))
        }
        fn $poor(q: Query<$name>) -> Query<$name> {
            q.filter($name::salary.eq(50_000))
        }
    };
}

developer! {
    /// `PoorDeveloperCalledJamis`: `default_scope { where(name: "Jamis", salary: 50000) }`.
    #[model(table_name = "developers", default_scope = poor_jamis_name, default_scope = poor_jamis_salary)]
    PoorJamis
}
poor_jamis!(PoorJamis, poor_jamis_name, poor_jamis_salary);

developer! {
    /// `InheritedPoorDeveloperCalledJamis < DeveloperCalledJamis`: a model has no parent to take a scope from, so it
    /// names the parent's before its own.
    #[model(table_name = "developers", default_scope = inherited_jamis, default_scope = inherited_poor)]
    InheritedPoorJamis
}
poor_jamis!(InheritedPoorJamis, inherited_jamis, inherited_poor);

developer! {
    /// `ModuleIncludedPoorDeveloperCalledJamis < DeveloperCalledJamis`: the second scope comes from `include SalaryDefaultScope`.
    #[model(table_name = "developers", default_scope = module_jamis, default_scope = module_poor)]
    ModulePoorJamis
}
poor_jamis!(ModulePoorJamis, module_jamis, module_poor);

developer! {
    /// `MultiplePoorDeveloperCalledJamis < DeveloperCalledJamis`: `default_scope { }` adds nothing, then the salary.
    #[model(table_name = "developers", default_scope = multiple_jamis, default_scope = multiple_none, default_scope = multiple_poor)]
    MultiplePoorJamis
}
poor_jamis!(MultiplePoorJamis, multiple_jamis, multiple_poor);
const fn multiple_none(q: Query<MultiplePoorJamis>) -> Query<MultiplePoorJamis> {
    q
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
    /// condition gives a new row no default.
    #[model(table_name = "developers", default_scope = david_text)]
    CalledDavidCond
}
fn david_text(q: Query<CalledDavidCond>) -> Query<CalledDavidCond> {
    q.filter(loco_orm::raw::condition("name = 'David'"))
}
