//! Unit AU (D209): the models of the autosave-through, autosave-callback-interleave and
//! association-callback rows.
#![allow(
    clippy::derive_partial_eq_without_eq,
    reason = "derived by the #[model(params)] macro expansion, which this crate cannot change"
)]
#![allow(missing_docs)]

use loco_orm::__private::SqlType;
use loco_orm::prelude::*;
use loco_orm::{Keyed, Member, Owner};

/// `Author` as `category.rb` reads it.
#[model(table_name = "authors")]
#[has_one(post: crate::ar::assoc::f1::Post, foreign_key = author_id)]
pub struct AuAuthor {
    pub id: Id<AuAuthor>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(AuAuthor);

/// `Category`: `has_many :categorizations`, `has_many :authors, through: :categorizations`,
/// over a `Categorization` that `repair_validations` made always invalid.
#[model(table_name = "categories")]
#[has_many(categorizations: StrictCategorization, foreign_key = category_id)]
#[has_many(authors: AuAuthor, through = categorizations, source = author)]
pub struct StrictCategory {
    pub id: Id<StrictCategory>,
    pub name: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub categorizations_count: Option<i32>,
}
crate::ser_model!(StrictCategory);

/// `Categorization.validate { |r| r.errors.add(:base, "Invalid Categorization") }`.
#[model(table_name = "categorizations", callbacks)]
#[belongs_to(category: StrictCategory, foreign_key = category_id)]
#[belongs_to(author: AuAuthor, foreign_key = author_id)]
pub struct StrictCategorization {
    pub id: Id<StrictCategorization>,
    pub category_id: Option<Id<StrictCategory>>,
    pub named_category_name: Option<String>,
    pub post_id: Option<i32>,
    pub author_id: Option<Id<AuAuthor>>,
    pub special: Option<bool>,
}
crate::ser_model!(StrictCategorization);

impl Callbacks for StrictCategorization {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.validate(|_, errors| errors.add_base("categorization", "Invalid Categorization"));
    }
}

// ---- `Car` with stored bulbs and tires attached to a new car ----------------------------------

/// `Car`: `has_many :bulbs`, `has_many :tires`.
#[model(table_name = "cars")]
#[has_many(bulbs: crate::ar::hm::HmBulb, foreign_key = car_id)]
#[has_many(tires: AuTire, foreign_key = car_id)]
#[has_many(callback_bulbs: AuCallbackBulb, foreign_key = car_id)]
pub struct AuCar {
    pub id: Id<AuCar>,
    pub name: Option<String>,
    pub engines_count: Option<i32>,
    pub bulbs_count: Option<i32>,
    #[column(default)]
    pub wheels_count: i32,
    #[column(default)]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(AuCar);

/// `Tire`: `belongs_to :car`.
#[model(table_name = "tires")]
#[belongs_to(car: AuCar, foreign_key = car_id)]
pub struct AuTire {
    pub id: Id<AuTire>,
    pub car_id: Option<Id<AuCar>>,
}
crate::ser_model!(AuTire);

// ---- the position of a has_one autosave among the model's callbacks ---------------------------

static LOG: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());

/// Record that a callback ran (Rails keeps these on the instance: `after_create_callbacks_stack`).
pub fn log(event: &'static str) {
    LOG.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(event);
}

/// The callbacks that ran since the last call, in order.
pub fn take_log() -> Vec<&'static str> {
    std::mem::take(
        &mut *LOG
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    )
}

/// `Eye` (`eye.rb`): callbacks registered before `has_one :iris`, the association's own autosave
/// (`Chain::autosave`), then callbacks registered after it.
#[model(table_name = "eyes", callbacks)]
#[has_one(iris: AuIris, foreign_key = eye_id, autosave)]
pub struct AuEye {
    pub id: Id<AuEye>,
}
crate::ser_model!(AuEye);

impl Callbacks for AuEye {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .after_create(|_| {
                log("eye:create");
                Ok(())
            })
            .after_update(|_| {
                log("eye:update");
                Ok(())
            })
            .after_save(|_| {
                log("eye:save");
                Ok(())
            })
            .autosave(Self::iris)
            .after_create(|_| {
                log("eye:create");
                Ok(())
            })
            .after_update(|_| {
                log("eye:update");
                Ok(())
            })
            .after_save(|_| {
                log("eye:save");
                Ok(())
            });
    }
}

/// `Iris` (`eye.rb`): `belongs_to :eye`.
#[model(table_name = "iris", callbacks)]
#[belongs_to(eye: AuEye, foreign_key = eye_id)]
pub struct AuIris {
    pub id: Id<AuIris>,
    pub eye_id: Option<Id<AuEye>>,
    pub color: Option<String>,
}
crate::ser_model!(AuIris);

impl Callbacks for AuIris {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .after_create(|_| {
                log("iris:create");
                Ok(())
            })
            .after_update(|_| {
                log("iris:update");
                Ok(())
            });
    }
}

/// For each time `trace` ran, whether the iris write (`written`) had not happened yet: Rails'
/// `!iris.persisted?` / `iris.has_changes_to_save?` read at that point.
#[must_use]
pub fn before_iris(log: &[&'static str], trace: &'static str, written: &'static str) -> Vec<bool> {
    let mut pending = true;
    let mut stack = Vec::new();
    for event in log {
        if *event == written {
            pending = false;
        } else if *event == trace {
            stack.push(pending);
        }
    }
    stack
}

// ---- association callbacks on a pirate's birds and parrots -------------------------------------

static SHIP_LOG: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn ship_log(entry: String) {
    SHIP_LOG
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(entry);
}

/// `pirate.ship_log`, cleared by the read.
pub fn take_ship_log() -> Vec<String> {
    std::mem::take(
        &mut *SHIP_LOG
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    )
}

/// `"#{callback}_#{record.class.name.downcase}_#{record.id || '<new>'}"` (`pirate.rb#log`).
fn logged<T: Keyed>(callback: &str, class: &str, member: Member<'_, T>) -> String {
    let id = member.stored().map_or_else(
        || "<new>".to_owned(),
        |row| crate::ser::bind(&row.key().to_bind()).to_string(),
    );
    format!("{callback}_{class}_{id}")
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "the Result/Option return is the callback shape this fn is registered as, and pub signatures are frozen for the tests"
)]
fn bird_before_add(_: Owner<'_, AuPirate>, bird: Member<'_, AuBird>) -> Result<()> {
    ship_log(logged("before_adding_method", "bird", bird));
    Ok(())
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "the Result/Option return is the callback shape this fn is registered as, and pub signatures are frozen for the tests"
)]
fn bird_after_add(_: Owner<'_, AuPirate>, bird: Member<'_, AuBird>) -> Result<()> {
    ship_log(logged("after_adding_method", "bird", bird));
    Ok(())
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "the Result/Option return is the callback shape this fn is registered as, and pub signatures are frozen for the tests"
)]
fn bird_before_remove(_: Owner<'_, AuPirate>, bird: Member<'_, AuBird>) -> Result<()> {
    ship_log(logged("before_removing_method", "bird", bird));
    Ok(())
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "the Result/Option return is the callback shape this fn is registered as, and pub signatures are frozen for the tests"
)]
fn bird_after_remove(_: Owner<'_, AuPirate>, bird: Member<'_, AuBird>) -> Result<()> {
    ship_log(logged("after_removing_method", "bird", bird));
    Ok(())
}

/// `birds_with_add` (`before_add: proc { |p, b| @@add_callback_called << b }`).
#[allow(
    clippy::unnecessary_wraps,
    reason = "the Result/Option return is the callback shape this fn is registered as, and pub signatures are frozen for the tests"
)]
fn bird_added_log(_: Owner<'_, AuPirate>, bird: Member<'_, AuBird>) -> Result<()> {
    ship_log(logged("before_add_proc", "bird", bird));
    Ok(())
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "the Result/Option return is the callback shape this fn is registered as, and pub signatures are frozen for the tests"
)]
fn parrot_before_add(_: Owner<'_, AuPirate>, parrot: Member<'_, AuParrot>) -> Result<()> {
    ship_log(logged("before_adding_method", "parrot", parrot));
    Ok(())
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "the Result/Option return is the callback shape this fn is registered as, and pub signatures are frozen for the tests"
)]
fn parrot_after_add(_: Owner<'_, AuPirate>, parrot: Member<'_, AuParrot>) -> Result<()> {
    ship_log(logged("after_adding_method", "parrot", parrot));
    Ok(())
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "the Result/Option return is the callback shape this fn is registered as, and pub signatures are frozen for the tests"
)]
fn parrot_before_remove(_: Owner<'_, AuPirate>, parrot: Member<'_, AuParrot>) -> Result<()> {
    ship_log(logged("before_removing_method", "parrot", parrot));
    Ok(())
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "the Result/Option return is the callback shape this fn is registered as, and pub signatures are frozen for the tests"
)]
fn parrot_after_remove(_: Owner<'_, AuPirate>, parrot: Member<'_, AuParrot>) -> Result<()> {
    ship_log(logged("after_removing_method", "parrot", parrot));
    Ok(())
}

/// `before_add: proc { |p, b| @@add_callback_called << b; p.birds_with_add_load.to_a }`: the load.
async fn birds_load<E: Primary>(
    pirate: Owner<'_, AuPirate>,
    _: Member<'_, AuBird>,
    db: &E,
) -> Result<()> {
    if let Owner::Stored(pirate) = pirate {
        pirate
            .related(AuPirate::birds_with_add_load)
            .all()
            .on(db)
            .await?;
    }
    Ok(())
}

/// `Pirate`: `birds_with_add` (nested, `allow_destroy`), `birds_with_method_callbacks` and `parrots_with_method_callbacks`, both with
/// `accepts_nested_attributes_for` (so autosave).
#[model(table_name = "pirates")]
#[has_many(
    birds_with_add: AuBird,
    foreign_key = pirate_id,
    nested(allow_destroy),
    before_add = bird_added_log
)]
#[has_many(
    birds_with_add_load: AuBird,
    foreign_key = pirate_id,
    nested(allow_destroy),
    before_add = bird_added_log,
    before_add_in = birds_load
)]
#[has_many(
    birds_with_method_callbacks: AuBird,
    foreign_key = pirate_id,
    autosave,
    before_add = bird_before_add,
    after_add = bird_after_add,
    before_remove = bird_before_remove,
    after_remove = bird_after_remove
)]
#[has_and_belongs_to_many(
    parrots_with_method_callbacks: AuParrot,
    join_table = "parrots_pirates",
    foreign_key = "pirate_id",
    association_foreign_key = "parrot_id",
    autosave,
    before_add = parrot_before_add,
    after_add = parrot_after_add,
    before_remove = parrot_before_remove,
    after_remove = parrot_after_remove
)]
pub struct AuPirate {
    pub id: Id<AuPirate>,
    #[validate(presence)]
    pub catchphrase: Option<String>,
    pub parrot_id: Option<i64>,
    pub non_validated_parrot_id: Option<i64>,
}
crate::ser_model!(AuPirate);

#[model(table_name = "birds", params, select_star)]
#[belongs_to(pirate: AuPirate, foreign_key = pirate_id)]
pub struct AuBird {
    pub id: Id<AuBird>,
    #[validate(presence)]
    pub name: Option<String>,
    pub pirate_id: Option<Id<AuPirate>>,
    pub color: Option<String>,
}
crate::ser_model!(AuBird);

#[model(table_name = "parrots")]
pub struct AuParrot {
    pub id: Id<AuParrot>,
    #[validate(presence)]
    pub name: Option<String>,
    #[column(default)]
    pub updated_count: Option<i32>,
}
crate::ser_model!(AuParrot);

/// The next id a table hands out: the Rails recorder's sequences are not reset between tests
/// (`use_transactional_tests = false`), so a recorded id depends on the run before it.
#[allow(
    clippy::missing_panics_doc,
    reason = "test-port helper that panics on a failed setup step by design; ports document the Rails row, not a # Panics contract"
)]
pub async fn seed_next_id(tx: &Transaction<'_>, table: &str, next: i64) {
    if crate::oracle::Dialect::current() == crate::oracle::Dialect::Postgres {
        loco_orm::raw::execute(&format!(
            "SELECT setval(pg_get_serial_sequence('{table}', 'id'), {next}, false)"
        ))
        .run()
        .on(tx)
        .await
        .expect("ok");
    } else {
        loco_orm::raw::execute(&format!(
            "DELETE FROM sqlite_sequence WHERE name = '{table}'"
        ))
        .run()
        .on(tx)
        .await
        .expect("ok");
        loco_orm::raw::execute(&format!(
            "INSERT INTO sqlite_sequence (name, seq) VALUES ('{table}', {})",
            next - 1
        ))
        .run()
        .on(tx)
        .await
        .expect("ok");
    }
}

// ---- `before_save :hi`, `after_save :bye` on a firm's contracts ---------------------------------

/// `Firm`: `has_many :contracts`.
#[model(table_name = "companies")]
#[has_many(contracts: AuContract, foreign_key = company_id)]
pub struct AuFirm {
    pub id: Id<AuFirm>,
    pub name: Option<String>,
}
crate::ser_model!(AuFirm);

/// `Contract`: `before_save :hi, :update_metadata`, `after_save :bye`; the counters are the log.
#[model(table_name = "contracts", callbacks)]
#[belongs_to(firm: AuFirm, foreign_key = company_id)]
pub struct AuContract {
    pub id: Id<AuContract>,
    pub developer_id: Option<i64>,
    pub company_id: Option<Id<AuFirm>>,
}
crate::ser_model!(AuContract);

impl Callbacks for AuContract {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .before_save(|_| {
                log("hi");
                Ok(())
            })
            .after_save(|_| {
                log("bye");
                Ok(())
            });
    }
}

/// How many times `event` was logged (Rails' `hi_count` / `bye_count`).
#[must_use]
pub fn count_of(log: &[&'static str], event: &'static str) -> usize {
    log.iter().filter(|e| **e == event).count()
}

// ---- `after_create { update_attribute(:author_id, comments.first.id) }` ------------------------

/// `PostWithAfterCreateCallback`: `has_many :comments`, then the callback that reads the saved
/// comment and writes the post (`Chain::autosave` stands where `has_many` stands).
#[model(table_name = "posts", callbacks)]
#[has_many(comments: AuComment, foreign_key = post_id)]
pub struct PostWithAfterCreate {
    pub id: Id<PostWithAfterCreate>,
    pub author_id: Option<i64>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(PostWithAfterCreate);

#[model(table_name = "comments")]
pub struct AuComment {
    pub id: Id<AuComment>,
    pub post_id: Id<PostWithAfterCreate>,
    pub body: String,
}
crate::ser_model!(AuComment);

impl Callbacks for PostWithAfterCreate {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.autosave(Self::comments);
    }

    async fn after_write<E: Executor>(&self, op: Op, db: &E) -> Result<()> {
        if op == Op::Create {
            let first = self
                .related(Self::comments)
                .order(AuComment::id)
                .first()
                .on(db)
                .await?;
            if let Some(comment) = first {
                self.clone()
                    .change()
                    .set(Self::author_id, comment.id.into_inner())
                    .update_in_hook()
                    .on(db)
                    .await?;
            }
        }
        Ok(())
    }
}

// ---- `after_create { update(first_name: "first name") }` before `has_many :references, autosave` --

/// `Person` of `test_autosave_works_even_when_other_callbacks_update_the_parent_model`: the
/// `after_create` that updates the person, then the autosaved `has_many :references`.
#[model(table_name = "people", callbacks)]
#[has_many(references: AuReference, foreign_key = person_id)]
pub struct AuCbPerson {
    pub id: Id<AuCbPerson>,
    pub first_name: String,
    #[column(default)]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(AuCbPerson);

/// `Reference`: a row a person adopts.
#[model(table_name = "references")]
pub struct AuReference {
    pub id: Id<AuReference>,
    pub person_id: Option<Id<AuCbPerson>>,
    #[column(default)]
    pub lock_version: Option<i32>,
}
crate::ser_model!(AuReference);

impl Callbacks for AuCbPerson {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.autosave(Self::references);
    }

    async fn after_write<E: Executor>(&self, op: Op, db: &E) -> Result<()> {
        if op == Op::Create {
            self.clone()
                .change()
                .set(Self::first_name, "first name")
                .update_in_hook()
                .on(db)
                .await?;
        }
        Ok(())
    }
}

// ---- a bulb whose `after_save` reads and saves its car ----------------------------------------

fn defaulty(q: Query<AuCallbackBulb>) -> Query<AuCallbackBulb> {
    q.filter(AuCallbackBulb::name.eq("defaulty"))
}

/// `Bulb` with `after_save { |record| record.car.bulbs.load }` /
/// `before_save { |record| record.car.save && count += 1 }`: the hook reads the car's bulbs
/// and saves the car, in the write's transaction (`after_write`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "bulbs", callbacks, default_scope = defaulty)]
#[belongs_to(car: AuCar, foreign_key = car_id)]
pub struct AuCallbackBulb {
    #[column(name = "ID")]
    pub id: Id<AuCallbackBulb>,
    pub car_id: Option<Id<AuCar>>,
    pub name: Option<String>,
}
crate::ser_model!(AuCallbackBulb);

impl Callbacks for AuCallbackBulb {
    async fn after_write<E: Executor>(&self, op: Op, db: &E) -> Result<()> {
        let Some(car_id) = self.car_id else {
            return Ok(());
        };
        if op == Op::Create {
            let car = AuCar::find(car_id).on(db).await?;
            car.related(AuCar::callback_bulbs).all().on(db).await?;
            car.change().update_in_hook().on(db).await?;
            log("bulb saved the car");
        }
        Ok(())
    }
}

// ---- a category over plain categorizations (the rows a through graph persists) ----------------

#[model(table_name = "categories")]
#[has_many(categorizations: AuCategorization, foreign_key = category_id)]
#[has_many(authors: AuAuthor, through = categorizations, source = author)]
pub struct AuCategory {
    pub id: Id<AuCategory>,
    pub name: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub categorizations_count: Option<i32>,
}
crate::ser_model!(AuCategory);

#[model(table_name = "categorizations")]
#[belongs_to(author: AuAuthor, foreign_key = author_id)]
pub struct AuCategorization {
    pub id: Id<AuCategorization>,
    pub category_id: Option<Id<AuCategory>>,
    pub named_category_name: Option<String>,
    pub post_id: Option<i32>,
    pub author_id: Option<Id<AuAuthor>>,
    pub special: Option<bool>,
}
crate::ser_model!(AuCategorization);

// ---- `callbacks_test.rb`: authors and posts, firms and clients, projects and developers ---------

static CB_LOG: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn cb_push(entry: String) {
    CB_LOG
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(entry);
}

/// The `post_log` / `developers_log` / `log` of the owner, cleared by the read.
pub fn take_cb_log() -> Vec<String> {
    std::mem::take(
        &mut *CB_LOG
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    )
}

fn id_text<T: Keyed>(member: Member<'_, T>) -> Option<String> {
    member
        .stored()
        .map(|row| crate::ser::bind(&row.key().to_bind()).to_string())
}

/// `log_before_adding`: `"before_adding#{object.id || '<new>'}"`.
#[allow(
    clippy::unnecessary_wraps,
    reason = "the Result/Option return is the callback shape this fn is registered as, and pub signatures are frozen for the tests"
)]
fn log_before_adding<S, T: Keyed>(_: Owner<'_, S>, post: Member<'_, T>) -> Result<()> {
    cb_push(format!(
        "before_adding{}",
        id_text(post).unwrap_or_else(|| "<new>".to_owned())
    ));
    Ok(())
}

/// `log_after_adding`: `"after_adding#{object.id}"` (nothing for a record with no id).
#[allow(
    clippy::unnecessary_wraps,
    reason = "the Result/Option return is the callback shape this fn is registered as, and pub signatures are frozen for the tests"
)]
fn log_after_adding<S, T: Keyed>(_: Owner<'_, S>, post: Member<'_, T>) -> Result<()> {
    cb_push(format!("after_adding{}", id_text(post).unwrap_or_default()));
    Ok(())
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "the Result/Option return is the callback shape this fn is registered as, and pub signatures are frozen for the tests"
)]
fn log_before_removing<S, T: Keyed>(_: Owner<'_, S>, post: Member<'_, T>) -> Result<()> {
    cb_push(format!(
        "before_removing{}",
        id_text(post).unwrap_or_default()
    ));
    Ok(())
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "the Result/Option return is the callback shape this fn is registered as, and pub signatures are frozen for the tests"
)]
fn log_after_removing<S, T: Keyed>(_: Owner<'_, S>, post: Member<'_, T>) -> Result<()> {
    cb_push(format!(
        "after_removing{}",
        id_text(post).unwrap_or_default()
    ));
    Ok(())
}

/// The proc callbacks: `"after_adding#{r.id || '<new>'}"`.
#[allow(
    clippy::unnecessary_wraps,
    reason = "the Result/Option return is the callback shape this fn is registered as, and pub signatures are frozen for the tests"
)]
fn proc_after_adding<S, T: Keyed>(_: Owner<'_, S>, post: Member<'_, T>) -> Result<()> {
    cb_push(format!(
        "after_adding{}",
        id_text(post).unwrap_or_else(|| "<new>".to_owned())
    ));
    Ok(())
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "the Result/Option return is the callback shape this fn is registered as, and pub signatures are frozen for the tests"
)]
fn proc_before_adding_proc<S, T: Keyed>(_: Owner<'_, S>, post: Member<'_, T>) -> Result<()> {
    cb_push(format!(
        "before_adding_proc{}",
        id_text(post).unwrap_or_else(|| "<new>".to_owned())
    ));
    Ok(())
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "the Result/Option return is the callback shape this fn is registered as, and pub signatures are frozen for the tests"
)]
fn proc_after_adding_proc<S, T: Keyed>(_: Owner<'_, S>, post: Member<'_, T>) -> Result<()> {
    cb_push(format!(
        "after_adding_proc{}",
        id_text(post).unwrap_or_else(|| "<new>".to_owned())
    ));
    Ok(())
}

/// `throw(:abort)`.
const fn throw_abort<S, T>(_: Owner<'_, S>, _: Member<'_, T>) -> Result<()> {
    Err(Error::aborted::<CbAuthor>(Op::Create))
}

/// `raise_exception`: `raise Exception.new("You can't add a post")`.
const fn raise_exception<S, T>(_: Owner<'_, S>, _: Member<'_, T>) -> Result<()> {
    Err(Error::aborted::<CbAuthor>(Op::Create))
}

/// `ensure_not_called`: the `after_*` of a cancelled operation must not run.
#[allow(
    clippy::unnecessary_wraps,
    reason = "the Result/Option return is the callback shape this fn is registered as, and pub signatures are frozen for the tests"
)]
fn ensure_not_called<S, T>(_: Owner<'_, S>, _: Member<'_, T>) -> Result<()> {
    cb_push("after callback ran".to_owned());
    Ok(())
}

#[model(table_name = "authors")]
#[has_many(
    posts_with_callbacks: CbPost,
    foreign_key = author_id,
    before_add = log_before_adding,
    after_add = log_after_adding,
    before_remove = log_before_removing,
    after_remove = log_after_removing
)]
#[has_many(
    posts_with_proc_callbacks: CbPost,
    foreign_key = author_id,
    before_add = log_before_adding,
    after_add = proc_after_adding,
    before_remove = log_before_removing,
    after_remove = log_after_removing
)]
#[has_many(
    posts_with_multiple_callbacks: CbPost,
    foreign_key = author_id,
    before_add = (log_before_adding, proc_before_adding_proc),
    after_add = (log_after_adding, proc_after_adding_proc)
)]
#[has_many(
    unchangeable_posts: CbPost,
    foreign_key = author_id,
    before_add = raise_exception,
    after_add = log_after_adding
)]
#[has_many(
    posts_with_thrown_callbacks: CbPost,
    foreign_key = author_id,
    before_add = throw_abort,
    after_add = ensure_not_called,
    before_remove = throw_abort,
    after_remove = ensure_not_called
)]
pub struct CbAuthor {
    pub id: Id<CbAuthor>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(CbAuthor);

#[model(table_name = "posts")]
#[belongs_to(author: CbAuthor, foreign_key = author_id)]
pub struct CbPost {
    pub id: Id<CbPost>,
    pub author_id: Option<Id<CbAuthor>>,
    pub title: String,
    pub body: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub legacy_comments_count: Option<i32>,
    #[column(default)]
    pub taggings_with_delete_all_count: Option<i32>,
    #[column(default)]
    pub taggings_with_destroy_count: Option<i32>,
    #[column(default)]
    pub tags_count: Option<i32>,
    #[column(default)]
    pub indestructible_tags_count: Option<i32>,
    #[column(default)]
    pub tags_with_destroy_count: Option<i32>,
    #[column(default)]
    pub tags_with_nullify_count: Option<i32>,
    pub deleted_at: Option<NaiveDateTime>,
}
crate::ser_model!(CbPost);

#[allow(
    clippy::unnecessary_wraps,
    reason = "the Result/Option return is the callback shape this fn is registered as, and pub signatures are frozen for the tests"
)]
fn firm_before_remove<T: Keyed>(_: Owner<'_, CbFirm>, client: Member<'_, T>) -> Result<()> {
    cb_push(format!(
        "before_remove{}",
        id_text(client).unwrap_or_default()
    ));
    Ok(())
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "the Result/Option return is the callback shape this fn is registered as, and pub signatures are frozen for the tests"
)]
fn firm_after_remove<T: Keyed>(_: Owner<'_, CbFirm>, client: Member<'_, T>) -> Result<()> {
    cb_push(format!(
        "after_remove{}",
        id_text(client).unwrap_or_default()
    ));
    Ok(())
}

/// `Firm`: `has_many :clients, dependent: :destroy, before_remove: .., after_remove: ..`.
#[model(table_name = "companies")]
#[has_many(
    clients: CbClient,
    foreign_key = firm_id,
    dependent = delete,
    before_remove = firm_before_remove,
    after_remove = firm_after_remove
)]
pub struct CbFirm {
    pub id: Id<CbFirm>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: String,
}
crate::ser_model!(CbFirm);

#[model(table_name = "companies")]
pub struct CbClient {
    pub id: Id<CbClient>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<i64>,
    pub name: String,
}
crate::ser_model!(CbClient);

/// `Project`: `has_and_belongs_to_many :developers_with_callbacks`, logged on the project.
#[model(table_name = "projects")]
#[has_and_belongs_to_many(
    developers_with_callbacks: CbDeveloper,
    join_table = "developers_projects",
    foreign_key = "project_id",
    association_foreign_key = "developer_id",
    before_add = proc_dev_before,
    after_add = proc_after_adding,
    before_remove = log_before_removing,
    after_remove = log_after_removing
)]
#[has_and_belongs_to_many(
    developers: CbDeveloper,
    join_table = "developers_projects",
    foreign_key = "project_id",
    association_foreign_key = "developer_id"
)]
pub struct CbProject {
    pub id: Id<CbProject>,
    pub name: Option<String>,
}
crate::ser_model!(CbProject);

#[allow(
    clippy::unnecessary_wraps,
    reason = "the Result/Option return is the callback shape this fn is registered as, and pub signatures are frozen for the tests"
)]
fn proc_dev_before<S, T: Keyed>(_: Owner<'_, S>, dev: Member<'_, T>) -> Result<()> {
    cb_push(format!(
        "before_adding{}",
        id_text(dev).unwrap_or_else(|| "<new>".to_owned())
    ));
    Ok(())
}

#[model(table_name = "developers")]
pub struct CbDeveloper {
    pub id: Id<CbDeveloper>,
    pub name: Option<String>,
}
crate::ser_model!(CbDeveloper);

// ---- a parrot with two habtm relations (`destroy_associations`) -------------------------------

#[model(table_name = "parrots")]
#[has_and_belongs_to_many(
    pirates: CbPirate,
    join_table = "parrots_pirates",
    foreign_key = "parrot_id",
    association_foreign_key = "pirate_id"
)]
#[has_and_belongs_to_many(
    treasures: CbTreasure,
    join_table = "parrots_treasures",
    foreign_key = "parrot_id",
    association_foreign_key = "treasure_id"
)]
pub struct CbParrot {
    pub id: Id<CbParrot>,
    pub name: Option<String>,
}
crate::ser_model!(CbParrot);

#[model(table_name = "pirates")]
pub struct CbPirate {
    pub id: Id<CbPirate>,
    pub catchphrase: Option<String>,
    pub parrot_id: Option<i32>,
    pub non_validated_parrot_id: Option<i32>,
    #[timestamp(none)]
    pub created_on: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(CbPirate);

#[model(table_name = "treasures")]
pub struct CbTreasure {
    pub id: Id<CbTreasure>,
    pub name: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub looter_type: Option<String>,
    pub looter_id: Option<i64>,
    pub ship_id: Option<i64>,
}
crate::ser_model!(CbTreasure);

// ---- records saved with a loaded association, and a pet whose owner is invalid ---------------

/// `Firm`: `has_one :account, foreign_key: "firm_id"` over the whole `accounts` row.
#[model(table_name = "companies")]
#[has_one(account: AuAccount, foreign_key = firm_id)]
pub struct AuLoadedFirm {
    pub id: Id<AuLoadedFirm>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
}
crate::ser_model!(AuLoadedFirm);

/// `Account`: `belongs_to :firm`.
#[model(table_name = "accounts")]
#[belongs_to(firm: AuLoadedFirm, foreign_key = firm_id)]
pub struct AuAccount {
    pub id: Id<AuAccount>,
    pub firm_id: Option<Id<AuLoadedFirm>>,
    pub firm_name: Option<String>,
    pub credit_limit: Option<i32>,
    pub status: Option<String>,
    // The 64-character `aaaa..` column is not mapped (Postgres cuts the name to 63): an update
    // writes the mapped columns only.
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(AuAccount);

/// `Owner` with `validate { errors.add(:base, :invalid) }`.
#[model(table_name = "owners", callbacks)]
pub struct InvalidOwner {
    #[primary_key]
    pub owner_id: i64,
    pub name: Option<String>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
    pub happy_at: Option<NaiveDateTime>,
    pub essay_id: Option<String>,
}
crate::ser_model!(InvalidOwner);

impl Callbacks for InvalidOwner {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.validate(|_, errors| errors.add_base("owner", "is invalid"));
    }
}

/// `Pet`: `belongs_to :owner, touch: true`.
#[model(table_name = "pets")]
#[belongs_to(owner: InvalidOwner, foreign_key = owner_id, touch)]
pub struct TouchPet {
    #[primary_key]
    pub pet_id: i64,
    pub name: Option<String>,
    pub owner_id: Option<i64>,
    #[column(name = "integer")]
    pub integer_: Option<i32>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(TouchPet);

// ---- a treasure whose habtm `rich_people` is not validated (`validate: false`) -----------------

/// `Treasure` (`treasure.rb`) with `has_and_belongs_to_many :rich_people, join_table:
/// "peoples_treasures", validate: false`.
#[model(table_name = "treasures")]
#[has_and_belongs_to_many(
    rich_people: AuRichPerson,
    join_table = "peoples_treasures",
    foreign_key = "treasure_id",
    association_foreign_key = "rich_person_id",
    validate = false
)]
pub struct AuTreasure {
    pub id: Id<AuTreasure>,
    pub name: Option<String>,
}
crate::ser_model!(AuTreasure);

/// `RichPerson` (`person.rb`): `first_name` is required, as the rule that `validate: false` must not run
/// (Rails' `before_validation` fills it in).
#[model(table_name = "people", callbacks)]
pub struct AuRichPerson {
    pub id: Id<AuRichPerson>,
    #[validate(presence)]
    pub first_name: Option<String>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(AuRichPerson);

/// `before_validation :run_before_create, on: :create` and `before_validation :run_before_validation`:
/// each appends its name to `first_name`.
impl Callbacks for AuRichPerson {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .before_validation_on(Op::Create, |draft| {
                let name = draft.get(Self::first_name).unwrap_or_default();
                draft.set(Self::first_name, format!("{name}run_before_create"));
                Ok(())
            })
            .before_validation(|draft| {
                let name = draft.get(Self::first_name).unwrap_or_default();
                draft.set(Self::first_name, format!("{name}run_before_validation"));
                Ok(())
            });
    }
}

/// `DestroyByParentBook` (`books`): `belongs_to :author`; `before_destroy :dont, unless:
/// :destroyed_by_association` (`dont` is `throw :abort`).
#[model(table_name = "books", callbacks)]
pub struct AuDestroyByParentBook {
    pub id: Id<AuDestroyByParentBook>,
    pub author_id: Option<Id<AuDestroyByParentAuthor>>,
}
crate::ser_model!(AuDestroyByParentBook);

impl Callbacks for AuDestroyByParentBook {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_destroy_by(|_, by_association| {
            if by_association {
                Ok(())
            } else {
                Err(Error::aborted::<Self>(Op::Delete))
            }
        });
    }
}

/// `DestroyByParentAuthor` (`authors`): `has_one :book, foreign_key: "author_id", dependent: :destroy`.
#[model(table_name = "authors")]
#[has_one(book: AuDestroyByParentBook, foreign_key = author_id, dependent = delete)]
pub struct AuDestroyByParentAuthor {
    pub id: Id<AuDestroyByParentAuthor>,
    pub name: Option<String>,
}
crate::ser_model!(AuDestroyByParentAuthor);

/// `Course` (`courses`, Rails' second test database): `has_and_belongs_to_many :professors`.
#[model(table_name = "courses")]
pub struct AuCourse {
    pub id: Id<AuCourse>,
    pub name: String,
    pub college_id: Option<i64>,
}
crate::ser_model!(AuCourse);

/// `Professor` (`professors`): `has_and_belongs_to_many :courses`.
#[model(table_name = "professors")]
#[has_and_belongs_to_many(
    courses: AuCourse,
    join_table = "courses_professors",
    foreign_key = "professor_id",
    association_foreign_key = "course_id"
)]
pub struct AuProfessor {
    pub id: Id<AuProfessor>,
    pub name: String,
}
crate::ser_model!(AuProfessor);

/// `Firm` for the raising-client rows: `has_many :clients_of_firm, foreign_key: "client_of"`.
#[model(table_name = "companies")]
#[has_many(clients_of_firm: AuRaiseClient, foreign_key = client_of, scope = |q| q.filter(AuRaiseClient::type_.eq("Client")).order(AuRaiseClient::id))]
pub struct AuRaiseFirm {
    pub id: Id<AuRaiseFirm>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
}
crate::ser_model!(AuRaiseFirm);

/// `Client` with `raise_on_save: true` (`before_save :raise_on_save_callback`, which raises
/// `Client::RaisedOnSave`). The attribute is not a column, so a client named `Bad` raises.
#[model(table_name = "companies", callbacks)]
#[belongs_to(firm: AuRaiseFirm, foreign_key = client_of)]
pub struct AuRaiseClient {
    pub id: Id<AuRaiseClient>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<Id<AuRaiseFirm>>,
    pub firm_name: Option<String>,
    pub name: Option<String>,
    pub client_of: Option<Id<AuRaiseFirm>>,
    #[column(default)]
    pub rating: Option<i64>,
    pub account_id: Option<i64>,
    #[column(default)]
    pub description: Option<String>,
    #[column(default)]
    pub status: Option<i32>,
}
crate::ser_model!(AuRaiseClient);

impl Callbacks for AuRaiseClient {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_save(|draft| {
            // An error of the hook's own, not `throw :abort`.
            if draft.get(Self::name).as_deref() == Some("Bad") {
                Err(Error::Configuration("raised on save".to_owned()))
            } else {
                Ok(())
            }
        });
    }
}
