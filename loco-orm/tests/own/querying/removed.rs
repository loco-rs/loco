//! What `clear`, `delete_all`, `replace` and an id list remove from a scoped association: the
//! rows the association loads, and no others. The expected rows are those Rails 8.1 leaves.
use super::*;

fn shown(q: Query<Dev>) -> Query<Dev> {
    q.filter(Dev::hidden.eq(false))
}

#[model(table_name = "own_rm_devs", default_scope = shown)]
pub struct Dev {
    pub id: Id<Dev>,
    pub name: String,
    pub hidden: bool,
}

#[model(table_name = "own_rm_projects")]
#[has_and_belongs_to_many(devs: Dev, join_table = "own_rm_links", foreign_key = "project_id", association_foreign_key = "dev_id")]
#[has_and_belongs_to_many(davids: Dev, join_table = "own_rm_links", foreign_key = "project_id", association_foreign_key = "dev_id", scope = |q| q.filter(Dev::name.eq("David")))]
#[has_and_belongs_to_many(jamises: Dev, join_table = "own_rm_links", foreign_key = "project_id", association_foreign_key = "dev_id", scope = |q| q.filter(Dev::name.eq("Jamis")))]
#[has_and_belongs_to_many(first_dev: Dev, join_table = "own_rm_links", foreign_key = "project_id", association_foreign_key = "dev_id", scope = |q| q.order(Dev::id.asc()).limit(1))]
#[has_and_belongs_to_many(namesakes: Dev, join_table = "own_rm_links", foreign_key = "project_id", association_foreign_key = "dev_id", scope_with = |q, owner| q.filter(Dev::name.eq(owner.name.clone())))]
#[has_and_belongs_to_many(once: Dev, join_table = "own_rm_links", foreign_key = "project_id", association_foreign_key = "dev_id", scope = |q| q.distinct())]
#[has_many(jobs: Job, foreign_key = project_id)]
#[has_many(held_jobs: Job, foreign_key = project_id, dependent = delete)]
#[has_many(first_job: Job, foreign_key = project_id, scope = |q| q.order(Job::id.asc()).limit(1))]
#[has_many(own_jobs: Job, foreign_key = project_id, scope_with = |q, owner| q.filter(Job::label.eq(owner.name.clone())))]
#[has_many(workers: Dev, through = jobs, source = dev)]
#[has_many(david_workers: Dev, through = jobs, source = dev, scope = |q| q.filter(Dev::name.eq("David")))]
#[has_many(first_worker: Dev, through = jobs, source = dev, scope = |q| q.order(Dev::id.asc()).limit(1))]
#[has_many(namesake_workers: Dev, through = jobs, source = dev, scope_with = |q, owner| q.filter(Dev::name.eq(owner.name.clone())))]
#[has_many(destroyed_davids: Dev, through = jobs, source = dev, dependent = delete, scope = |q| q.filter(Dev::name.eq("David")))]
#[has_many(nullified_davids: Dev, through = jobs, source = dev, dependent = nullify, scope = |q| q.filter(Dev::name.eq("David")))]
#[has_many(own_workers: Dev, through = own_jobs, source = dev)]
#[has_many(first_job_workers: Dev, through = first_job, source = dev)]
pub struct Project {
    pub id: Id<Project>,
    pub name: String,
}

#[model(table_name = "own_rm_jobs")]
#[belongs_to(project: Project)]
#[belongs_to(dev: Dev, optional)]
pub struct Job {
    pub id: Id<Job>,
    pub project_id: Id<Project>,
    pub dev_id: Option<Id<Dev>>,
    #[column(default)]
    pub label: String,
}

/// Developers 1 David, 2 Jamis, 3 David (hidden by the default scope), 4 David, and a project
/// named David with the given links, in both join tables. The first job is labelled David.
async fn staffed(name: &str, links: &[i64]) -> Vec<(Db, Project)> {
    let mut out = Vec::new();
    for options in targets(name).await {
        let db = Db::connect_with(options).await.unwrap();
        let key = if db.dialect() == Dialect::Postgres {
            "bigserial PRIMARY KEY"
        } else {
            "INTEGER PRIMARY KEY"
        };
        for table in [
            format!("own_rm_devs (id {key}, name text NOT NULL, hidden boolean NOT NULL)"),
            format!("own_rm_projects (id {key}, name text NOT NULL)"),
            "own_rm_links (project_id bigint NOT NULL, dev_id bigint NOT NULL)".to_owned(),
            format!(
                "own_rm_jobs (id {key}, project_id bigint NOT NULL, dev_id bigint, \
                 label text NOT NULL DEFAULT '')"
            ),
        ] {
            run(&db, &format!("CREATE TABLE {table}")).await;
        }
        run(
            &db,
            "INSERT INTO own_rm_devs VALUES (1, 'David', false), (2, 'Jamis', false), \
             (3, 'David', true), (4, 'David', false)",
        )
        .await;
        run(
            &db,
            "INSERT INTO own_rm_projects VALUES (1, 'David'), (2, 'Other')",
        )
        .await;
        // The other project's rows are never touched.
        run(&db, "INSERT INTO own_rm_links VALUES (2, 1)").await;
        run(
            &db,
            "INSERT INTO own_rm_jobs (project_id, dev_id) VALUES (2, 1)",
        )
        .await;
        for (at, link) in links.iter().enumerate() {
            let label = if at == 0 { "David" } else { "" };
            run(&db, &format!("INSERT INTO own_rm_links VALUES (1, {link})")).await;
            run(
                &db,
                &format!(
                    "INSERT INTO own_rm_jobs (project_id, dev_id, label) \
                     VALUES (1, {link}, '{label}')"
                ),
            )
            .await;
        }
        let project = Project::find(1).on(&db).await.unwrap();
        out.push((db, project));
    }
    out
}

/// The developer keys project 1 is linked to in `table`, `0` for a cleared key.
async fn left(db: &Db, table: &str) -> Vec<i64> {
    let mut of = Vec::new();
    for project in 1..=2 {
        let rows = raw::query::<(i64,)>(&format!(
            "SELECT coalesce(dev_id, 0) FROM {table} WHERE project_id = {project} ORDER BY 1"
        ));
        let rows = rows.all().on(db).await.unwrap();
        of.push(rows.into_iter().map(|(key,)| key).collect::<Vec<_>>());
    }
    assert_eq!(of.pop().unwrap(), [1], "the other project's rows");
    of.pop().unwrap()
}

/// Run `$body` on fresh rows linked to `$links`, on each database: it answers the count, and
/// `$left` is what stays of `$table`.
macro_rules! check {
    ($name:literal, $table:literal, $links:expr, $count:expr, $left:expr, |$p:ident, $db:ident| $body:expr) => {
        for ($db, $p) in staffed(concat!("own_rm_", $name), &$links).await {
            let n: u64 = $body;
            let what = stringify!($body);
            let on = $db.dialect();
            assert_eq!(
                (n, left(&$db, $table).await),
                ($count, Vec::from($left)),
                "{on:?}: {what}"
            );
        }
    };
}

/// Developers of these keys, hidden ones too, in this order.
async fn devs(db: &Db, keys: &[i64]) -> Vec<Dev> {
    let rows = Dev::unscoped().all().on(db).await.unwrap();
    keys.iter()
        .map(|key| {
            rows.iter()
                .find(|d| d.id == Id::from(*key))
                .unwrap()
                .clone()
        })
        .collect()
}

/// `99` is a developer that no longer exists.
const ALL: [i64; 5] = [1, 2, 3, 4, 99];

#[tokio::test]
async fn clear_removes_the_join_rows_of_a_many_to_many_s_members_only() {
    check!("hc1", "own_rm_links", ALL, 2, [2, 3, 99], |p, db| p
        .assoc(Project::davids)
        .clear()
        .on(&db)
        .await
        .unwrap());
    check!("hc2", "own_rm_links", ALL, 3, [3, 99], |p, db| p
        .assoc(Project::devs)
        .clear()
        .on(&db)
        .await
        .unwrap());
    check!("hc3", "own_rm_links", ALL, 1, [2, 3, 4, 99], |p, db| p
        .assoc(Project::first_dev)
        .clear()
        .on(&db)
        .await
        .unwrap());
    check!("hc4", "own_rm_links", ALL, 2, [2, 3, 99], |p, db| p
        .assoc(Project::namesakes)
        .clear()
        .on(&db)
        .await
        .unwrap());
    check!("hc5", "own_rm_links", [1, 1, 2], 3, [], |p, db| p
        .assoc(Project::once)
        .clear()
        .on(&db)
        .await
        .unwrap());
}

#[tokio::test]
async fn replace_unlinks_the_members_of_a_many_to_many_only() {
    check!("hr1", "own_rm_links", ALL, 0, [2, 3, 99], |p, db| p
        .assoc(Project::davids)
        .replace(&[])
        .on(&db)
        .await
        .unwrap());
    check!("hr2", "own_rm_links", ALL, 1, [2, 2, 3, 99], |p, db| p
        .assoc(Project::davids)
        .replace(&devs(&db, &[2]).await)
        .on(&db)
        .await
        .unwrap());
    check!("hr3", "own_rm_links", ALL, 1, [3, 3, 99], |p, db| p
        .assoc(Project::devs)
        .replace(&devs(&db, &[3]).await)
        .on(&db)
        .await
        .unwrap());
    check!("hr4", "own_rm_links", ALL, 0, [3, 4, 99], |p, db| p
        .assoc(Project::devs)
        .set_ids([4])
        .on(&db)
        .await
        .unwrap());
    check!("hr5", "own_rm_links", [1, 1, 2], 1, [1], |p, db| p
        .assoc(Project::devs)
        .replace(&devs(&db, &[1]).await)
        .on(&db)
        .await
        .unwrap());
    check!("hr6", "own_rm_links", [1, 2], 1, [1, 1], |p, db| p
        .assoc(Project::devs)
        .replace(&devs(&db, &[1, 1]).await)
        .on(&db)
        .await
        .unwrap());
    check!("hr7", "own_rm_links", [1, 1, 2], 0, [1, 1], |p, db| p
        .assoc(Project::once)
        .replace(&devs(&db, &[1]).await)
        .on(&db)
        .await
        .unwrap());
    check!("hr8", "own_rm_links", ALL, 1, [2, 2, 3, 4, 99], |p, db| p
        .assoc(Project::first_dev)
        .replace(&devs(&db, &[2]).await)
        .on(&db)
        .await
        .unwrap());
    check!("hr9", "own_rm_links", ALL, 1, [2, 2, 3, 99], |p, db| p
        .assoc(Project::namesakes)
        .replace(&devs(&db, &[2]).await)
        .on(&db)
        .await
        .unwrap());
}

/// Two id lists over one join table: each is the list of its own association (Rails'
/// `test_habtm_saving_multiple_relationships`).
#[tokio::test]
async fn two_id_lists_over_one_join_table_keep_each_others_rows() {
    for (db, _) in staffed("own_rm_two", &[]).await {
        run(&db, "DELETE FROM own_rm_projects WHERE id = 1").await;
        let new = Project::new()
            .set(Project::id, Id::from(1))
            .set(Project::name, "New")
            .create()
            .on(&db)
            .await
            .unwrap();
        new.assoc(Project::davids)
            .set_ids([1, 4])
            .on(&db)
            .await
            .unwrap();
        new.assoc(Project::jamises)
            .set_ids([2])
            .on(&db)
            .await
            .unwrap();
        let all = new.related(Project::devs).order(Dev::id.asc());
        let names = all.pluck(Dev::id).on(&db).await.unwrap();
        assert_eq!(names, [1, 2, 4].map(Id::from));
    }
}

#[tokio::test]
async fn clear_removes_the_join_rows_of_a_through_s_members_only() {
    check!("tc1", "own_rm_jobs", ALL, 2, [2, 3, 99], |p, db| p
        .assoc(Project::david_workers)
        .clear()
        .on(&db)
        .await
        .unwrap());
    check!("tc2", "own_rm_jobs", ALL, 3, [3, 99], |p, db| p
        .assoc(Project::workers)
        .clear()
        .on(&db)
        .await
        .unwrap());
    check!("tc3", "own_rm_jobs", ALL, 1, [2, 3, 4, 99], |p, db| p
        .assoc(Project::first_worker)
        .clear()
        .on(&db)
        .await
        .unwrap());
    check!("tc4", "own_rm_jobs", ALL, 2, [2, 3, 99], |p, db| p
        .assoc(Project::namesake_workers)
        .clear()
        .on(&db)
        .await
        .unwrap());
    check!("tc5", "own_rm_jobs", ALL, 2, [2, 3, 99], |p, db| p
        .assoc(Project::destroyed_davids)
        .clear()
        .on(&db)
        .await
        .unwrap());
    check!("tc6", "own_rm_jobs", ALL, 2, [0, 0, 2, 3, 99], |p, db| p
        .assoc(Project::nullified_davids)
        .clear()
        .on(&db)
        .await
        .unwrap());
    check!("tc7", "own_rm_jobs", ALL, 2, [2, 3, 99], |p, db| {
        let workers = p.assoc(Project::david_workers);
        // Rails: "Valid values are :nullify or :delete_all".
        let refused = workers.delete_all(Dependent::Delete).on(&db).await;
        assert!(matches!(refused, Err(loco_orm::Error::Configuration(_))));
        workers
            .delete_all(Dependent::DeleteAll)
            .on(&db)
            .await
            .unwrap()
    });
    // Through a link that takes the owner or a limit, only that link's rows are written.
    check!("tc8", "own_rm_jobs", [1, 1, 2], 1, [1, 2], |p, db| p
        .assoc(Project::own_workers)
        .clear()
        .on(&db)
        .await
        .unwrap());
    check!("tc9", "own_rm_jobs", [1, 1, 2], 1, [1, 2], |p, db| p
        .assoc(Project::first_job_workers)
        .clear()
        .on(&db)
        .await
        .unwrap());
}

#[tokio::test]
async fn replace_unlinks_the_members_of_a_through_only() {
    check!("tr1", "own_rm_jobs", ALL, 0, [2, 3, 99], |p, db| p
        .assoc(Project::david_workers)
        .replace(&[])
        .on(&db)
        .await
        .unwrap());
    check!("tr2", "own_rm_jobs", ALL, 1, [2, 2, 3, 99], |p, db| p
        .assoc(Project::david_workers)
        .replace(&devs(&db, &[2]).await)
        .on(&db)
        .await
        .unwrap());
    check!("tr3", "own_rm_jobs", ALL, 1, [2, 2, 3, 99], |p, db| p
        .assoc(Project::destroyed_davids)
        .replace(&devs(&db, &[2]).await)
        .on(&db)
        .await
        .unwrap());
    check!(
        "tr4",
        "own_rm_jobs",
        ALL,
        1,
        [0, 0, 2, 2, 3, 99],
        |p, db| p
            .assoc(Project::nullified_davids)
            .replace(&devs(&db, &[2]).await)
            .on(&db)
            .await
            .unwrap()
    );
    check!("tr5", "own_rm_jobs", [1, 1, 2], 1, [1], |p, db| p
        .assoc(Project::workers)
        .replace(&devs(&db, &[1]).await)
        .on(&db)
        .await
        .unwrap());
    check!("tr6", "own_rm_jobs", [1, 1, 2], 1, [1], |p, db| {
        let held = devs(&db, &[1, 1, 2]).await;
        p.assoc(Project::workers)
            .replace_over(&held, &held[..1])
            .on(&db)
            .await
            .unwrap()
    });
    check!("tr7", "own_rm_jobs", [1, 1, 2], 1, [1, 2], |p, db| p
        .assoc(Project::david_workers)
        .replace(&devs(&db, &[1]).await)
        .on(&db)
        .await
        .unwrap());
    check!("tr8", "own_rm_jobs", ALL, 0, [3, 4, 99], |p, db| p
        .assoc(Project::workers)
        .set_ids([4])
        .on(&db)
        .await
        .unwrap());
    check!("tr9", "own_rm_jobs", [1, 1, 2], 0, [1, 1, 2], |p, db| p
        .assoc(Project::first_worker)
        .replace(&devs(&db, &[1]).await)
        .on(&db)
        .await
        .unwrap());
    check!("tr10", "own_rm_jobs", [1, 1, 2], 0, [1, 2], |p, db| p
        .assoc(Project::own_workers)
        .replace(&[])
        .on(&db)
        .await
        .unwrap());
    check!("tr11", "own_rm_jobs", [1, 1, 2], 0, [1, 2], |p, db| p
        .assoc(Project::first_job_workers)
        .replace(&[])
        .on(&db)
        .await
        .unwrap());
}

#[tokio::test]
async fn delete_reaches_no_join_row_outside_the_link_s_scope() {
    check!("td1", "own_rm_jobs", [1, 1, 2], 0, [1, 1, 2], |p, db| p
        .assoc(Project::own_workers)
        .delete(&devs(&db, &[2]).await[0])
        .on(&db)
        .await
        .unwrap());
    check!("td2", "own_rm_jobs", [1, 1, 2], 1, [1, 2], |p, db| p
        .assoc(Project::first_job_workers)
        .delete(&devs(&db, &[1]).await[0])
        .on(&db)
        .await
        .unwrap());
    // A target outside the association's own scope is unlinked when it is named.
    check!("td3", "own_rm_jobs", ALL, 1, [1, 3, 4, 99], |p, db| p
        .assoc(Project::david_workers)
        .delete(&devs(&db, &[2]).await[0])
        .on(&db)
        .await
        .unwrap());
    check!("td4", "own_rm_links", ALL, 1, [1, 3, 4, 99], |p, db| p
        .assoc(Project::davids)
        .delete(&devs(&db, &[2]).await[0])
        .on(&db)
        .await
        .unwrap());
}

/// The labels of `rows`, in order.
fn labels(rows: &[Job]) -> Vec<&str> {
    rows.iter().map(|job| job.label.as_str()).collect()
}

#[tokio::test]
async fn a_collection_is_changed_by_key_and_replaced_in_the_order_it_had() {
    for (db, project) in staffed("rm_by_key", &[1, 2, 4]).await {
        let jobs = project.assoc(Project::held_jobs);
        for (n, job) in jobs.load().on(&db).await.unwrap().iter().enumerate() {
            let label = ["a", "b", "c"][n];
            job.change()
                .set(Job::label, label)
                .update()
                .on(&db)
                .await
                .unwrap();
        }
        let held = jobs.load().on(&db).await.unwrap().into_vec();
        let (a, b, c) = (held[0].clone(), held[1].clone(), held[2].clone());

        // The ones that stay keep their place; the ones that join follow.
        let gone = jobs.destroy_ids([b.id]).on(&db).await.unwrap();
        assert_eq!(labels(&gone), ["b"]);
        assert!(jobs.destroy_ids([b.id]).on(&db).await.unwrap().is_empty());
        let new = Job::new().set(Job::label, "d");
        let d = jobs.create(new).on(&db).await.unwrap();
        let now = jobs
            .replace(&[d.clone(), c.clone(), a.clone()])
            .on(&db)
            .await
            .unwrap();
        assert_eq!(labels(&now), ["a", "c", "d"]);
        let now = jobs.replace(&[d.clone(), c.clone()]).on(&db).await.unwrap();
        assert_eq!(labels(&now), ["c", "d"]);

        // Over held rows: the same records cost no statement, whatever their order.
        let same = [d.clone(), c.clone()];
        let kept = jobs.replace_over(&now, &same).on(&db).await.unwrap();
        assert_eq!(labels(&kept), ["c", "d"]);
        let left = jobs
            .replace_over(&kept, std::slice::from_ref(&d))
            .on(&db)
            .await
            .unwrap();
        assert_eq!(labels(&left), ["d"]);
        assert_eq!(jobs.ids().on(&db).await.unwrap(), [d.id]);
    }
}

#[tokio::test]
async fn a_held_collection_takes_in_what_it_makes_first() {
    for (db, project) in staffed("rm_first_or", &[]).await {
        let mut jobs = project.assoc(Project::jobs).load().on(&db).await.unwrap();
        let shape = |label: &str| Job::new().set(Job::label, label);
        let entry = jobs.first_or_initialize(shape("x")).on(&db).await.unwrap();
        assert!(matches!(entry, loco_orm::Entry::Built(_)));
        assert_eq!((jobs.len(), jobs.size().on(&db).await.unwrap()), (0, 1));
        // The built one is the first now, so nothing is created.
        let (_, created) = jobs.first_or_create(shape("y")).on(&db).await.unwrap();
        assert!(!created);
        assert_eq!(jobs.save_built().on(&db).await.unwrap(), 1);

        let mut fresh = project
            .assoc(Project::own_jobs)
            .load()
            .on(&db)
            .await
            .unwrap();
        let (entry, created) = fresh.first_or_create(shape("David")).on(&db).await.unwrap();
        assert!(created && matches!(entry, loco_orm::Entry::Stored(_)));
        assert_eq!(labels(fresh.as_slice()), ["David"]);
        let (_, created) = fresh.first_or_create(shape("David")).on(&db).await.unwrap();
        assert!(!created);

        // With a condition: its equalities start the new one, and a second call finds it.
        let named = || Job::label.eq("q");
        let (made, created) = fresh
            .find_or_create_by(Job::dev_id.eq(Id::new(1)), shape("David"))
            .on(&db)
            .await
            .unwrap();
        assert_eq!((made.dev_id, created), (Some(Id::new(1)), true));
        assert_eq!(fresh.as_slice().last().map(|job| job.id), Some(made.id));
        let (found, created) = fresh
            .find_or_create_by(Job::dev_id.eq(Id::new(1)), shape("David"))
            .on(&db)
            .await
            .unwrap();
        assert_eq!((found.id, created, fresh.len()), (made.id, false, 2));
        let mut all = project.assoc(Project::jobs).load().on(&db).await.unwrap();
        let entry = all
            .find_or_initialize_by(named(), Job::new())
            .on(&db)
            .await
            .unwrap();
        assert!(
            matches!(entry, loco_orm::Entry::Built(job) if job.get(Job::label).as_deref() == Some("q"))
        );
        assert_eq!(all.built().len(), 1);

        // New records are saved together or not at all: the second one's key is taken.
        let mut pair = project.assoc(Project::jobs).collection();
        let before = pair.size().on(&db).await.unwrap();
        pair.build(shape("fine"));
        pair.build(shape("taken").set(Job::id, made.id));
        assert!(pair.save_built().on(&db).await.is_err());
        assert_eq!(pair.built().len(), 2);
        let stored = project.assoc(Project::jobs).collection();
        assert_eq!(stored.size().on(&db).await.unwrap(), before);

        // `many?` and `one?` count the new records too, read or not.
        let small = Project::new()
            .set(Project::id, Id::new(90))
            .set(Project::name, "small");
        let small = small.create().on(&db).await.unwrap();
        let mut few = small.assoc(Project::jobs).collection();
        assert!(!few.many().on(&db).await.unwrap() && !few.exactly_one().on(&db).await.unwrap());
        few.build(shape("only"));
        assert!(!few.many().on(&db).await.unwrap() && few.exactly_one().on(&db).await.unwrap());
        few.save_built().on(&db).await.unwrap();
        let mut few = small.assoc(Project::jobs).collection();
        assert!(!few.many().on(&db).await.unwrap() && few.exactly_one().on(&db).await.unwrap());
        few.build(shape("a"));
        assert!(few.many().on(&db).await.unwrap() && !few.exactly_one().on(&db).await.unwrap());
        few.build(shape("b"));
        assert!(few.many().on(&db).await.unwrap() && !few.exactly_one().on(&db).await.unwrap());
        few.load().on(&db).await.unwrap();
        assert_eq!(few.size().on(&db).await.unwrap(), 3);
        assert!(few.many().on(&db).await.unwrap() && !few.exactly_one().on(&db).await.unwrap());

        // `last(n)`: from memory, the new records last; unloaded, a query.
        jobs.reload().on(&db).await.unwrap();
        jobs.build(shape("z"));
        assert_eq!(jobs.last_n(2).on(&db).await.unwrap().len(), 2);
        let mut unread = project.assoc(Project::jobs).collection();
        let last = unread.last_n(1).on(&db).await.unwrap();
        assert!(matches!(&last[..], [loco_orm::Entry::Stored(job)] if job.id == made.id));
        assert!(!unread.loaded());
    }
}
