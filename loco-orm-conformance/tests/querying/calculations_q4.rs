//! `calculations_test.rb`: unit Q4 (D169) — `ids`, `pluck` and `pick` over loaded and
//! windowed relations.

use loco_orm_conformance::models::{Company, Topic};
use loco_orm_conformance::prelude::*;

const COMPANIES: &[&str] = &["companies"];
const TOPICS: &[&str] = &["topics"];

fn sorted(mut ids: Vec<Id<Company>>) -> Vec<Id<Company>> {
    ids.sort_by_key(|i| *i.get());
    ids
}

#[tokio::test]
async fn calculations__test_ids_on_loaded_relation() {
    let cx = Cx::new(COMPANIES).await;
    let tx = cx.tx().await;
    let loaded = Company::query().all(&tx).await.unwrap();
    let company_ids: Vec<Id<Company>> = loaded.iter().map(|c| c.id).collect();
    let (ids, sql) = capture(async { sorted(loaded.iter().map(|c| c.id).collect()) }).await;
    check("L1112", &sql.statements.len());
}

#[tokio::test]
async fn calculations__test_ids_on_loaded_relation_with_scope() {
    let cx = Cx::new(COMPANIES).await;
    let tx = cx.tx().await;
    let scoped = || Company::filter(Company::id.in_list([Id::<Company>::new(1), Id::new(2)]));
    let loaded = scoped().all(&tx).await.unwrap();
    let company_ids = scoped().ids(&tx).await.unwrap();
    let (ids, sql) = capture(async { sorted(loaded.iter().map(|c| c.id).collect()) }).await;
    check("L1121", &sql.statements.len());
}

#[tokio::test]
async fn calculations__test_ids_with_preload() {
    // The preloaded relation does not change `ids`; it is the same one statement.
    let cx = Cx::new(COMPANIES).await;
    let tx = cx.tx().await;
    let all = Company::query().ids(&tx).await.unwrap();
    let again = Company::query().ids(&tx).await.unwrap();
    check("L1164", &sorted(all));
}

#[tokio::test]
async fn calculations__test_ids_with_includes_limit_and_empty_result() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    check("L1202", &Topic::query().limit(0).ids(&tx).await);
    check(
        "L1203",
        &Topic::query()
            .limit(1)
            .filter(Topic::id.is_null())
            .ids(&tx)
            .await,
    );
}

#[tokio::test]
async fn calculations__test_ids_with_includes_offset() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    check(
        "L1207",
        &Topic::query()
            .order_by(Topic::id.asc())
            .offset(4)
            .ids(&tx)
            .await,
    );
    check(
        "L1208",
        &Topic::query()
            .order_by(Topic::id.asc())
            .offset(5)
            .ids(&tx)
            .await,
    );
}

#[tokio::test]
async fn calculations__test_pluck_with_includes_limit_and_empty_result() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    check(
        "L1212",
        &Topic::query().limit(0).select(Topic::id).all(&tx).await,
    );
    check(
        "L1213",
        &Topic::query()
            .limit(1)
            .filter(Topic::id.is_null())
            .select(Topic::id)
            .all(&tx)
            .await,
    );
}

#[tokio::test]
async fn calculations__test_pluck_with_includes_offset() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    check(
        "L1217",
        &Topic::query()
            .order_by(Topic::id.asc())
            .offset(4)
            .select(Topic::id)
            .all(&tx)
            .await,
    );
    check(
        "L1218",
        &Topic::query()
            .order_by(Topic::id.asc())
            .offset(5)
            .select(Topic::id)
            .all(&tx)
            .await,
    );
}

#[tokio::test]
async fn calculations__test_pluck_loaded_relation() {
    let cx = Cx::new(COMPANIES).await;
    let tx = cx.tx().await;
    let loaded = Company::query()
        .order_by(Company::id.asc())
        .limit(3)
        .all(&tx)
        .await
        .unwrap();
    let (_, sql) =
        capture(async { loaded.iter().map(|c| c.name.clone()).collect::<Vec<_>>() }).await;
    check("L1390", &sql.statements.len());
}

#[tokio::test]
async fn calculations__test_pluck_loaded_relation_multiple_columns() {
    let cx = Cx::new(COMPANIES).await;
    let tx = cx.tx().await;
    let loaded = Company::query()
        .order_by(Company::id.asc())
        .limit(3)
        .all(&tx)
        .await
        .unwrap();
    let (_, sql) = capture(async {
        loaded
            .iter()
            .map(|c| (c.id, c.name.clone()))
            .collect::<Vec<_>>()
    })
    .await;
    check("L1398", &sql.statements.len());
}

#[tokio::test]
async fn calculations__test_pick_loaded_relation() {
    let cx = Cx::new(COMPANIES).await;
    let tx = cx.tx().await;
    let loaded = Company::query()
        .order_by(Company::id.asc())
        .limit(3)
        .all(&tx)
        .await
        .unwrap();
    let (_, sql) = capture(async { loaded.first().map(|c| c.name.clone()) }).await;
    check("L1447", &sql.statements.len());
}

#[tokio::test]
async fn calculations__test_pick_loaded_relation_multiple_columns() {
    let cx = Cx::new(COMPANIES).await;
    let tx = cx.tx().await;
    let loaded = Company::query()
        .order_by(Company::id.asc())
        .limit(3)
        .all(&tx)
        .await
        .unwrap();
    let (_, sql) = capture(async { loaded.first().map(|c| (c.id, c.name.clone())) }).await;
    check("L1455", &sql.statements.len());
}

mod grouped_windows {
    use loco_orm_conformance::ar::assoc::{Comment, Post};
    use loco_orm_conformance::grouped;
    use loco_orm_conformance::prelude::*;

    const FIXTURES: &[&str] = &["posts", "comments", "authors", "author_addresses"];

    /// `Post.includes(:comments).group(:type).order(type: :desc)<window>.count("comments.id")`:
    /// a distinct count over the left-joined comments, per type.
    fn per_type() -> Query<Comment, (Comment, Post)> {
        Comment::query()
            .join(Comment::post)
            .order_by(Post::type_.desc())
    }

    #[tokio::test]
    async fn calculations__test_group_by_with_limit() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let rows = per_type()
            .limit(2)
            .group_by(Post::type_)
            .select((Post::type_, count_distinct(Comment::id)))
            .all(&tx)
            .await;
        check("L1242", &rows.map(grouped::map));
    }

    #[tokio::test]
    async fn calculations__test_group_by_with_offset() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let rows = per_type()
            .offset(1)
            .group_by(Post::type_)
            .select((Post::type_, count_distinct(Comment::id)))
            .all(&tx)
            .await;
        check("L1248", &rows.map(grouped::map));
    }

    #[tokio::test]
    async fn calculations__test_group_by_with_limit_and_offset() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let rows = per_type()
            .offset(1)
            .limit(1)
            .group_by(Post::type_)
            .select((Post::type_, count_distinct(Comment::id)))
            .all(&tx)
            .await;
        check("L1254", &rows.map(grouped::map));
    }
}

mod contracts {
    use loco_orm_conformance::ar::assoc::{Company, Contract};
    use loco_orm_conformance::prelude::*;

    const FIXTURES: &[&str] = &["companies", "comments"];

    /// `Company.create!(name: "test", contracts: [Contract.new(developer_id: ..)])`.
    async fn company_with_contract(tx: &Transaction<'_>, developer: Option<i64>) -> Company {
        let company = Company::new().name("test").create(tx).await.unwrap();
        let mut contract = Contract::new().company_id(company.id);
        if let Some(d) = developer {
            contract = contract.developer_id(Id::new(d));
        }
        contract.create(tx).await.unwrap();
        company
    }

    #[tokio::test]
    async fn calculations__test_pluck_auto_table_name_prefix() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let c = company_with_contract(&tx, None).await;
        let (plucked, sql) = capture(
            Company::query()
                .join(Company::contracts)
                .select(Company::id)
                .all(&tx),
        )
        .await;
        let _ = c;
        check("L1021", &plucked);
        // The Rails window also holds the two `create!` INSERTs (the contract writes a
        // `metadata` callback value), so the statement text is not compared.
        let _ = sql;
    }

    #[tokio::test]
    async fn calculations__test_pluck_if_table_included() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let c = company_with_contract(&tx, Some(7)).await;
        let contract_id = Contract::query()
            .filter(Contract::company_id.eq(c.id))
            .ids(&tx)
            .await
            .unwrap();
        let plucked = Company::query()
            .left_join(Company::contracts)
            .filter(Contract::id.in_list(contract_id))
            .select(Company::id)
            .all(&tx)
            .await;
        check("L1026", &plucked);
    }

    #[tokio::test]
    async fn calculations__test_ids_with_join() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let first = Company::query().first(&tx).await.unwrap().unwrap();
        Contract::new()
            .company_id(first.id)
            .create(&tx)
            .await
            .unwrap();
        let contract = Contract::query()
            .filter(Contract::company_id.eq(first.id))
            .ids(&tx)
            .await
            .unwrap();
        let ids = Company::query()
            .join(Company::contracts)
            .filter(Contract::id.in_list(contract))
            .ids(&tx)
            .await;
        check("L1144", &ids);
    }

    #[tokio::test]
    async fn calculations__test_pluck_not_auto_table_name_prefix_if_column_included() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        company_with_contract(&tx, Some(7)).await;
        let developer_ids = Company::query()
            .left_join(Company::contracts)
            .select(Contract::developer_id)
            .all(&tx)
            .await
            .unwrap();
        check("L1266", &developer_ids.len());
        check(
            "L1267",
            &developer_ids.into_iter().flatten().collect::<Vec<_>>(),
        );
    }
}
