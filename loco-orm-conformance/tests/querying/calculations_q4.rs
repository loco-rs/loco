//! `calculations_test.rb`: unit Q4 (D169) — `ids`, `pluck` and `pick` over loaded and
//! windowed relations.

mod grouped_windows {
    use loco_orm_conformance::ar::assoc::{Comment, Post};
    use loco_orm_conformance::grouped;
    use loco_orm_conformance::prelude::*;

    const FIXTURES: &[&str] = &["posts", "comments", "authors", "author_addresses"];

    /// `Post.includes(:comments).group(:type).order(type: :desc)<window>.count("comments.id")`:
    /// a distinct count of the comments the eager load joins, per type.
    macro_rules! per_type {
        () => {
            Post::query()
                .eager_load(Post::comments)
                .order(Post::type_.desc())
                .group(Post::type_)
        };
    }

    #[tokio::test]
    async fn calculations__test_group_by_with_limit() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let rows = per_type!()
            .limit(2)
            .select((Post::type_, count_distinct(Comment::id)))
            .all()
            .on(&tx)
            .await;
        check("L1242", &rows.map(grouped::map));
    }

    #[tokio::test]
    async fn calculations__test_group_by_with_offset() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let rows = per_type!()
            .offset(1)
            .select((Post::type_, count_distinct(Comment::id)))
            .all()
            .on(&tx)
            .await;
        check("L1248", &rows.map(grouped::map));
    }

    #[tokio::test]
    async fn calculations__test_group_by_with_limit_and_offset() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let rows = per_type!()
            .offset(1)
            .limit(1)
            .select((Post::type_, count_distinct(Comment::id)))
            .all()
            .on(&tx)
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
        let company = Company::new()
            .set(Company::name, "test")
            .create()
            .on(tx)
            .await
            .unwrap();
        let mut contract = Contract::new().set(Contract::company_id, company.id);
        if let Some(d) = developer {
            contract = contract.set(Contract::developer_id, Id::new(d));
        }
        contract.create().on(tx).await.unwrap();
        company
    }

    #[tokio::test]
    async fn calculations__test_pluck_auto_table_name_prefix() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        company_with_contract(&tx, None).await;
        let (plucked, _sql) = capture(
            Company::query()
                .joins(Company::contracts)
                .select(Company::id)
                .all()
                .on(&tx),
        )
        .await;
        check("L1021", &plucked);
    }

    #[tokio::test]
    async fn calculations__test_pluck_if_table_included() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let c = company_with_contract(&tx, Some(7)).await;
        let contract = c
            .related(Company::contracts)
            .first()
            .on(&tx)
            .await
            .required()
            .unwrap();
        let plucked = Company::query()
            .eager_load(Company::contracts)
            .filter(Contract::id.eq(contract.id))
            .pluck(Company::id)
            .on(&tx)
            .await;
        check("L1026", &plucked);
    }

    #[tokio::test]
    async fn calculations__test_ids_with_join() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let first = Company::query().first().on(&tx).await.unwrap().unwrap();
        Contract::new()
            .set(Contract::company_id, first.id)
            .create()
            .on(&tx)
            .await
            .unwrap();
        let contract = Contract::query()
            .filter(Contract::company_id.eq(first.id))
            .ids()
            .on(&tx)
            .await
            .unwrap();
        let ids = Company::query()
            .joins(Company::contracts)
            .filter(Contract::id.in_list(contract))
            .ids()
            .on(&tx)
            .await;
        check("L1144", &ids);
    }

    #[tokio::test]
    async fn calculations__test_pluck_not_auto_table_name_prefix_if_column_included() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        company_with_contract(&tx, Some(7)).await;
        // `includes(:contracts)` with a pluck of a column of its table is an eager load.
        let ids = Company::query()
            .eager_load(Company::contracts)
            .pluck(Contract::developer_id)
            .on(&tx)
            .await
            .unwrap();
        check("L1266#0", &Company::query().count().on(&tx).await);
        check("L1266#0", &ids.len());
        check("L1267", &ids.into_iter().flatten().collect::<Vec<_>>());
    }
}
