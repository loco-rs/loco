//! Migrations: one table with a column of every portable type and option.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateSchemadumpx;

impl Change for CreateSchemadumpx {
    fn change(&self, s: &mut Schema) {
        s.create_table("sink", |t| {
            t.id();
            t.string("s").limit(20).default("x");
            t.string("s_free").null();
            t.text("t").null();
            t.integer("i").default(5);
            t.bigint("b").null();
            t.small_integer("sm").null();
            t.float("f").null();
            t.double("d").null();
            t.decimal("dec", 10, 2).default("1.50");
            t.boolean("flag").default(true);
            t.date("on_day").null();
            t.datetime("at").null();
            t.datetime("at3").precision(3).null();
            t.time("tod").null();
            t.binary("blob").null();
            t.json("meta").null();
            t.string("labelled").null().comment("a comment");
        });
        s.add_index("sink", "s").unique().name("uniq_sink_s");
        s.add_index("sink", ["i", "flag"].as_slice())
            .name("idx_sink_i_flag");
        s.add_index("sink", "b")
            .name("idx_sink_b_partial")
            .where_("b IS NOT NULL");
        s.create_table("sink_parts", |t| {
            t.id();
            t.bigint("sink_id");
            t.integer("qty").default(1);
            t.foreign_key("sink")
                .column("sink_id")
                .on_delete(OnDelete::Cascade);
            t.check_constraint("qty_positive", "qty > 0");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_schemadumpx", CreateSchemadumpx),
    )
    .up()
    .await
    .expect("migrate");
}
