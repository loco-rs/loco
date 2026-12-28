//! `autosave_association_test.rb`: assigning a record before the owner is saved (D2534). A
//! `Graph` holds the assignment (`attached` is Rails' `firm.account` before the save); what the
//! save stored is read back. Whole-record values carry sequence ids and are not compared: the
//! ports check the scalar lines.
use loco_orm_conformance::ar::assoc::a5::*;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["companies", "accounts"];

async fn firms_named(name: &str, tx: &Transaction<'_>) -> i64 {
    Firm::query()
        .filter(Firm::name.eq(name))
        .count()
        .on(tx)
        .await
        .unwrap()
}

/// `firm.account`, read through the association.
async fn account_of(firm: &Firm, tx: &Transaction<'_>) -> Option<Id<Account>> {
    let account = firm.related(Firm::account).first().on(tx).await.unwrap();
    account.map(|a| a.id)
}

/// `client.firm`, read through the association.
async fn firm_of(client: &Client, tx: &Transaction<'_>) -> Option<Id<Firm>> {
    let firm = client.related(Client::firm).first().on(tx).await.unwrap();
    firm.map(|f| f.id)
}

async fn clients_named(name: &str, tx: &Transaction<'_>) -> i64 {
    Client::query()
        .filter(Client::name.eq(name))
        .count()
        .on(tx)
        .await
        .unwrap()
}

#[tokio::test]
async fn autosave_association__test_assignment_before_parent_saved() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `firm = Firm.new("name" => "GlobalMegaCorp"); firm.account = a = Account.find(1)`.
    let a = Account::find(1).on(&tx).await.unwrap();
    let graph = Graph::create(Firm::new().set(Firm::name, "GlobalMegaCorp"))
        .has_one(Firm::account, Graph::of(&a));
    check_held(
        "L251",
        &["refute_predicate"],
        firms_named("GlobalMegaCorp", &tx).await == 0,
    );
    let held = graph.targets(Firm::account);
    check_held(
        "L252",
        &["assert_equal"],
        held.len() == 1 && held[0].key_text() == Some(a.id.to_string()),
    );
    let saved = graph.save().on(&tx).await;
    check("L253", &saved.is_ok());
    let firm = saved.unwrap();
    check_held(
        "L254",
        &["assert_equal"],
        account_of(&firm, &tx).await == Some(a.id),
    );
    // `firm.association(:account).reload`: read again from the stored firm.
    let firm = Firm::find(firm.id).on(&tx).await.unwrap();
    check_held(
        "L256",
        &["assert_equal"],
        account_of(&firm, &tx).await == Some(a.id),
    );
}

#[tokio::test]
async fn autosave_association__test_assignment_before_either_saved() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `firm.account = a = Account.new("credit_limit" => 1000)`.
    let graph = Graph::create(Firm::new().set(Firm::name, "GlobalMegaCorp")).has_one(
        Firm::account,
        Account::new().set(Account::credit_limit, 1000),
    );
    check_held(
        "L262",
        &["refute_predicate"],
        firms_named("GlobalMegaCorp", &tx).await == 0,
    );
    let held = graph.targets(Firm::account);
    check_held("L263", &["refute_predicate"], held[0].new_record());
    check_held(
        "L264",
        &["assert_equal"],
        held.len() == 1 && held[0].get(Account::credit_limit) == Some(1000),
    );
    let saved = graph.save().on(&tx).await;
    check("L265", &saved.is_ok());
    let firm = saved.unwrap();
    check_held(
        "L266",
        &["assert_predicate"],
        firms_named("GlobalMegaCorp", &tx).await == 1,
    );
    let stored = Account::find_by(Account::credit_limit.eq(1000));
    let a = stored.on(&tx).await.unwrap().map(|a| a.id);
    check_held("L267", &["assert_predicate"], a.is_some());
    check_held("L268", &["assert_equal"], account_of(&firm, &tx).await == a);
    // `firm.association(:account).reload`: read again from the stored firm.
    let firm = Firm::find(firm.id).on(&tx).await.unwrap();
    check_held("L270", &["assert_equal"], account_of(&firm, &tx).await == a);
}

#[tokio::test]
async fn autosave_association__test_assignment_before_parent_saved_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `client = Client.first; apple = Firm.new("name" => "Apple"); client.firm = apple`.
    let client = Client::query()
        .filter(Client::type_.eq("Client"))
        .order(Client::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let graph = Graph::of(&client).belongs_to(Client::firm, Firm::new().set(Firm::name, "Apple"));
    let held = graph.targets(Client::firm);
    check_held(
        "L425",
        &["assert_equal"],
        held.len() == 1 && held[0].get(Firm::name) == Some("Apple".to_owned()),
    );
    check_held(
        "L426",
        &["refute_predicate"],
        firms_named("Apple", &tx).await == 0,
    );
    let saved = graph.save().on(&tx).await;
    check("L427", &saved.is_ok());
    let client = saved.unwrap();
    // `apple.save`: saved with the client already.
    check("L428", &(firms_named("Apple", &tx).await == 1));
    check_held(
        "L429",
        &["assert_predicate"],
        firms_named("Apple", &tx).await == 1,
    );
    let apple = Firm::find_by(Firm::name.eq("Apple"))
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check_held(
        "L430",
        &["assert_equal"],
        firm_of(&client, &tx).await == Some(apple.id),
    );
    // `client.association(:firm).reload`: read again from the stored client.
    let client = Client::find(client.id).on(&tx).await.unwrap();
    check_held(
        "L432",
        &["assert_equal"],
        firm_of(&client, &tx).await == Some(apple.id),
    );
}

#[tokio::test]
async fn autosave_association__test_assignment_before_either_saved_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `final_cut = Client.new("name" => "Final Cut"); final_cut.firm = Firm.new("name" => "Apple")`.
    let graph = Graph::create(Client::new().set(Client::name, "Final Cut"))
        .belongs_to(Client::firm, Firm::new().set(Firm::name, "Apple"));
    check_held(
        "L439",
        &["refute_predicate"],
        clients_named("Final Cut", &tx).await == 0,
    );
    check_held(
        "L440",
        &["refute_predicate"],
        firms_named("Apple", &tx).await == 0,
    );
    let saved = graph.save().on(&tx).await;
    check("L441", &saved.is_ok());
    let client = saved.unwrap();
    check_held(
        "L442",
        &["assert_predicate"],
        clients_named("Final Cut", &tx).await == 1,
    );
    check_held(
        "L443",
        &["assert_predicate"],
        firms_named("Apple", &tx).await == 1,
    );
    let apple = Firm::find_by(Firm::name.eq("Apple"))
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check_held(
        "L444",
        &["assert_equal"],
        firm_of(&client, &tx).await == Some(apple.id),
    );
    // `final_cut.association(:firm).reload`: read again from the stored client.
    let client = Client::find(client.id).on(&tx).await.unwrap();
    check_held(
        "L446",
        &["assert_equal"],
        firm_of(&client, &tx).await == Some(apple.id),
    );
}

#[tokio::test]
async fn autosave_association__test_should_not_generate_validation_methods_for_has_one_associations_without_validate_true(
) {
    let _cx = Cx::new(FIXTURES).await;
    // `refute_respond_to @pirate, :validate_associated_records_for_non_validated_ship`: a `has_one`
    // without `validate: true` does not validate its record, so an invalid one is let through.
    let graph = Graph::create(Pirate::new().set(Pirate::catchphrase, "Arr"))
        .has_one(Pirate::non_validated_ship, Ship::new());
    check("L2367", &graph.validate().is_ok());
}

#[tokio::test]
async fn autosave_association__test_should_not_generate_validation_methods_for_belongs_to_associations_without_validate_true(
) {
    let _cx = Cx::new(FIXTURES).await;
    // `refute_respond_to @pirate, :validate_associated_records_for_non_validated_parrot`.
    let graph = Graph::create(Pirate::new().set(Pirate::catchphrase, "Arr"))
        .belongs_to(Pirate::non_validated_parrot, Parrot::new());
    check("L2375", &graph.validate().is_ok());
}

use loco_orm_conformance::ar::assoc::xf3::*;

/// `member.save` with `member.organization` loaded, whose `save` raises: the loaded stored target
/// is the graph's attachment, and a `has_one :through` target is never saved by its owner.
#[tokio::test]
async fn autosave_association__test_should_not_has_one_through_model() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let org = Xf3Organization::new().create().on(&tx).await.unwrap();
    let member = Xf3Member::new().create().on(&tx).await.unwrap();
    Xf3MemberDetail::new()
        .set(Xf3MemberDetail::organization_id, Some(org.id))
        .set(Xf3MemberDetail::member_id, Some(member.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let loaded = member
        .related(Xf3Member::organization)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // Changed as well, so a save of the organization would write it and raise.
    let outcome = Graph::of(&member)
        .through_one(
            Xf3Member::organization,
            Graph::update(loaded.change().set(Xf3Organization::name, "Pirates")),
            Xf3MemberDetail::new(),
        )
        .save()
        .on(&tx)
        .await;
    check_held("L1889", &["assert_nothing_raised"], outcome.is_ok());
}

// ---- the rows that needed a library change or a model of their own (D2536) ----------------------------

use loco_orm_conformance::ar::assoc::xf2::*;
use loco_orm_conformance::oracle::check_passes;
use loco_orm_conformance::sql::capture_counted;

#[tokio::test]
async fn autosave_association__test_should_rollback_destructions_if_an_exception_occurred_while_saving_habtm(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let pirate = XfCycPirate::new()
        .set(
            XfCycPirate::catchphrase,
            "Don' botharrr talkin' like one, savvy?",
        )
        .create()
        .on(&tx)
        .await
        .unwrap();
    for i in 0..2 {
        pirate
            .assoc(XfCycPirate::parrots)
            .create(XfParrot::new().set(XfParrot::name, format!("parrots_{i}")))
            .on(&tx)
            .await
            .unwrap();
    }
    let read = || {
        pirate
            .related(XfCycPirate::parrots)
            .order(XfParrot::id)
            .all()
            .on(&tx)
    };
    let parrots = read().await.unwrap();
    let before: Vec<_> = parrots.iter().map(|p| (p.id, p.name.clone())).collect();
    let outcome = Graph::of(&pirate)
        .habtm(XfCycPirate::parrots_raising, Destroy(parrots[0].clone()))
        .habtm(XfCycPirate::parrots_raising, Destroy(parrots[1].clone()))
        .save()
        .on(&tx)
        .await;
    check_err("L1627", &outcome);
    let after: Vec<_> = read()
        .await
        .unwrap()
        .iter()
        .map(|p| (p.id, p.name.clone()))
        .collect();
    check_passes("L1628", after == before);
}

#[tokio::test]
async fn autosave_association__test_changed_for_autosave_should_handle_cycles() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let pirate = XfCycPirate::new()
        .set(
            XfCycPirate::catchphrase,
            "Don' botharrr talkin' like one, savvy?",
        )
        .create()
        .on(&tx)
        .await
        .unwrap();
    let ship = XfCycShip::new()
        .set(XfCycShip::name, "Nights Dirty Lightning")
        .set(XfCycShip::pirate_id, pirate.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // Rails' fixtures and earlier statements have read the schema of these tables already (its
    // `SCHEMA` reads are not counted); run the same save once so that holds here too.
    Graph::of(&ship)
        .belongs_to(
            XfCycShip::pirate,
            Graph::of(&pirate).has_one(XfCycPirate::ship, Graph::of(&ship)),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    {
        let (r, _sql, _control) = capture_counted(Graph::of(&ship).save().on(&tx)).await;
        r.unwrap();
        let (r, _sql, _control) = capture_counted(
            Graph::of(&ship)
                .belongs_to(XfCycShip::pirate, Graph::of(&pirate))
                .save()
                .on(&tx),
        )
        .await;
        r.unwrap();
        let (r, _sql, _control) = capture_counted(Graph::of(&pirate).save().on(&tx)).await;
        r.unwrap();
    }
    // `@ship.pirate = @pirate; assert_no_queries { @ship.save! }`
    let (saved, sql, control) = capture_counted(
        Graph::of(&ship)
            .belongs_to(
                XfCycShip::pirate,
                Graph::of(&pirate).has_one(XfCycPirate::ship, Graph::of(&ship)),
            )
            .save()
            .on(&tx),
    )
    .await;
    saved.unwrap();
    check("L1691", &(sql.statements.len() + control));
    // `@parrot = @pirate.parrots.create(name: ..); @parrot.name = "changed_name"`
    let parrot = pirate
        .assoc(XfCycPirate::parrots)
        .create(XfParrot::new().set(XfParrot::name, "some_name"))
        .on(&tx)
        .await
        .unwrap();
    let (saved, sql, control) = Box::pin(capture_counted(
        Graph::of(&ship)
            .belongs_to(
                XfCycShip::pirate,
                Graph::of(&pirate)
                    .habtm_loaded(
                        XfCycPirate::parrots,
                        Graph::update(parrot.clone().change().set(XfParrot::name, "changed_name")),
                    )
                    .has_one(XfCycPirate::ship, Graph::of(&ship)),
            )
            .save()
            .on(&tx),
    ))
    .await;
    saved.unwrap();
    check("L1695", &(sql.statements.len() + control));
    let parrot = XfParrot::find(parrot.id).on(&tx).await.unwrap();
    let (saved, sql, control) = Box::pin(capture_counted(
        Graph::of(&ship)
            .belongs_to(
                XfCycShip::pirate,
                Graph::of(&pirate)
                    .habtm_loaded(XfCycPirate::parrots, Graph::of(&parrot))
                    .has_one(XfCycPirate::ship, Graph::of(&ship)),
            )
            .save()
            .on(&tx),
    ))
    .await;
    saved.unwrap();
    check("L1696", &(sql.statements.len() + control));
}

#[tokio::test]
async fn autosave_association__test_should_not_saved_for_unchanged_sti_type_on_polymorphic_association(
) {
    let cx = Cx::isolated(&[]).await;
    loco_orm::raw::execute("ALTER TABLE humans ADD COLUMN type varchar")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    let tx = cx.tx().await;
    XF_FACE_SAVES.store(0, std::sync::atomic::Ordering::SeqCst);
    let face = XfFace::new().create().on(&tx).await.unwrap();
    let human = Graph::create(XfSuperHuman::new().set(XfSuperHuman::name, "S. Human"))
        .has_one(XfSuperHuman::polymorphic_face, Graph::of(&face))
        .save()
        .on(&tx)
        .await
        .unwrap();
    let face = XfFace::find(face.id).on(&tx).await.unwrap();
    Graph::update(
        human
            .clone()
            .change()
            .set(XfSuperHuman::name, "Super Human"),
    )
    .has_one(XfSuperHuman::polymorphic_face, Graph::of(&face))
    .save()
    .on(&tx)
    .await
    .unwrap();
    let row = XfFaceRow::find(Id::new(*face.id.get()))
        .on(&tx)
        .await
        .unwrap();
    check("L1835", &row.polymorphic_human_type);
    check_passes("L1836", row.polymorphic_human_id == Some(*human.id.get()));
    check(
        "L1839",
        &XF_FACE_SAVES.load(std::sync::atomic::Ordering::SeqCst),
    );
}

/// `Author`: `has_one :first_post` and `has_one :comment_on_first_post, through: :first_post`.
#[model(table_name = "authors")]
#[has_one(first_post: FirstPost, foreign_key = author_id)]
#[has_one(comment_on_first_post: LoudComment, through = first_post, source = comments)]
pub struct FirstPostAuthor {
    pub id: Id<FirstPostAuthor>,
    pub name: String,
}

/// `FirstPost`: `default_scope { where(id: 1) }`.
#[model(table_name = "posts", default_scope = only_the_first)]
#[has_many(comments: LoudComment, foreign_key = post_id)]
pub struct FirstPost {
    pub id: Id<FirstPost>,
    pub author_id: Option<Id<FirstPostAuthor>>,
    pub title: String,
    pub body: String,
}

fn only_the_first(q: Query<FirstPost>) -> Query<FirstPost> {
    q.filter(FirstPost::id.eq(Id::new(1)))
}

/// The comment whose `save` raises after `super`.
#[model(table_name = "comments", callbacks)]
pub struct LoudComment {
    pub id: Id<LoudComment>,
    pub post_id: Id<FirstPost>,
    pub body: String,
}

impl Callbacks for LoudComment {
    #[allow(
        clippy::unused_async_trait_impl,
        reason = "the trait method is async; the impl must keep the signature"
    )]
    async fn after_write<E: Executor>(&self, op: Op, _db: &E) -> Result<()> {
        if op == Op::Update {
            return Err(Error::Configuration("Oh noes!".to_owned()));
        }
        Ok(())
    }
}

/// `class << author.comment_on_first_post; def save(**) super; raise; end; end; author.save`: the
/// loaded comment of the first post is not saved with the author.
#[tokio::test]
async fn autosave_association__test_should_not_reversed_has_one_through_model() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `Author.create! name: "David"` first, so that no author has the comment's id.
    let mut author = None;
    for name in ["David", "Sergiy"] {
        let new = FirstPostAuthor::new().set(FirstPostAuthor::name, name);
        author = Some(new.create().on(&tx).await.unwrap());
    }
    let author = author.unwrap();
    let post = FirstPost::new()
        .set(FirstPost::id, Id::new(1))
        .set(FirstPost::author_id, author.id)
        .set(FirstPost::title, "foo")
        .set(FirstPost::body, "bar")
        .create()
        .on(&tx)
        .await
        .unwrap();
    LoudComment::new()
        .set(LoudComment::post_id, post.id)
        .set(LoudComment::body, "cool comment")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let author = FirstPostAuthor::query()
        .filter(FirstPostAuthor::id.eq(author.id))
        .includes(FirstPostAuthor::comment_on_first_post)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let comment = author
        .comment_on_first_post()
        .expect("the comment on the first post")
        .clone();
    // The loaded comment is changed as well, so a save of it would write it and raise.
    let renamed = (*author).clone().change();
    let outcome = Graph::update(renamed.set(FirstPostAuthor::name, "Sergey"))
        .through_one(
            FirstPostAuthor::comment_on_first_post,
            Graph::update(comment.change().set(LoudComment::body, "cooler comment")),
            FirstPost::new(),
        )
        .save()
        .on(&tx)
        .await;
    check_held("L1910", &["assert_nothing_raised"], outcome.is_ok());
}
