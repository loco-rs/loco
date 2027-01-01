//! Sums of decimal columns in a select list: `SQLite` adds them as floats.
use loco_orm::sql::{coalesce_joined, sum, sum_distinct, Window};

use super::*;

#[model(table_name = "lines")]
pub struct Line {
    pub id: Id<Line>,
    pub shop: String,
    #[column(decimal(10, 2))]
    pub price: Decimal,
}

/// A shop and its sum.
#[projection(Line)]
pub struct Total {
    pub shop: String,
    #[select(sum(Line::price))]
    pub total: Option<Decimal>,
}

fn d(text: &str) -> Decimal {
    text.parse().unwrap()
}

/// `516.56 + 993.35 + 518.79` is 2028.6999999999998 in floats, and Rails' `sum` reads it as 2028.7.
#[tokio::test]
async fn a_selected_sum_of_a_decimal_column_has_its_scale() {
    for db in shops("own_qs_summed").await {
        let kind = "decimal(10, 2) NOT NULL";
        run(
            &db,
            &format!("CREATE TABLE lines (id bigint, shop text NOT NULL, price {kind})"),
        )
        .await;
        run(
            &db,
            "INSERT INTO lines VALUES (1, 'a', 516.56), (2, 'a', 993.35), (3, 'a', 518.79), (4, 'b', 0.1), (5, 'b', 0.2)",
        )
        .await;
        let (a, b) = (d("2028.70"), d("0.30"));
        let shop = || Line::query().filter(Line::shop.eq("a"));
        let by_shop = || Line::query().order(Line::shop.asc()).group(Line::shop);

        assert_eq!(shop().sum(Line::price).on(&db).await.unwrap(), Some(a));
        let one = shop().select(sum(Line::price));
        assert_eq!(one.all().on(&db).await.unwrap(), [Some(a)]);
        let pairs = by_shop().select((Line::shop, sum(Line::price)));
        assert_eq!(
            pairs.all().on(&db).await.unwrap(),
            [("a".to_owned(), Some(a)), ("b".to_owned(), Some(b))]
        );
        let named = by_shop().select_as::<Total>().all().on(&db).await.unwrap();
        let named: Vec<_> = named.into_iter().map(|t| (t.shop, t.total)).collect();
        assert_eq!(
            named,
            [("a".to_owned(), Some(a)), ("b".to_owned(), Some(b))]
        );
        let plucked = shop().pluck(sum_distinct(Line::price));
        assert_eq!(plucked.on(&db).await.unwrap(), [Some(a)]);

        // With a filter, a window, a fallback, or as part of another sum.
        let few = shop().select(sum(Line::price).filter(Line::id.gt(Id::new(0))));
        assert_eq!(few.all().on(&db).await.unwrap(), [Some(a)]);
        let all = shop().select(sum(Line::price).over(Window::new()));
        assert_eq!(all.all().on(&db).await.unwrap(), [Some(a); 3]);
        let or = shop().select(coalesce_joined(sum(Line::price), d("0")));
        assert_eq!(or.all().on(&db).await.unwrap(), [a]);
        let twice = shop().select(sum(Line::price) + sum(Line::price));
        assert_eq!(twice.all().on(&db).await.unwrap(), [Some(d("4057.40"))]);
        // The fallback is not cut to the column's scale.
        let none = Line::query().filter(Line::id.eq(Id::new(0)));
        let or = none.select(coalesce_joined(sum(Line::price), d("0.125")));
        assert_eq!(or.all().on(&db).await.unwrap(), [d("0.125")]);
        // A product has digits of its own.
        let product = Line::query().filter(Line::id.eq(Id::new(4)));
        let product = product.select(sum(Line::price * d("0.25")));
        assert_eq!(product.all().on(&db).await.unwrap(), [Some(d("0.025"))]);
        db.close().await;
    }
}
