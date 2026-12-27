// fixtures_test.rb:402 `topics(nil)` and `topics([nil])` raise. A fixture accessor takes the label of
// a fixture row (`&str`), and the one for several a list of labels: `None` is not one.
use loco_orm::fixtures::Fixtures;
use loco_orm::prelude::*;

#[model]
pub struct Topic {
    pub id: Id<Topic>,
}

async fn topics(fx: &Fixtures, tx: &Transaction<'_>) -> Result<()> {
    fx.get::<Topic>(None::<&str>).on(tx).await?;
    fx.get_all::<Topic>(&[None::<&str>]).on(tx).await?;
    Ok(())
}

fn main() {}
// probe-expects: E0308
