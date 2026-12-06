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
        company_with_contract(&tx, None).await;
        let (plucked, sql) = capture(
            Company::query()
                .join(Company::contracts)
                .select(Company::id)
                .all(&tx),
        )
        .await;
        check("L1021", &plucked);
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
