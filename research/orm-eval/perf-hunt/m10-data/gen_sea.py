#!/usr/bin/env python3
"""Same 30-model chain as loco-orm-bench/gen_models.py, as SeaORM 2.0 entities in the sea-orm-cli (compact) format."""
n = 30
nm = lambda k: f"item{k:02d}"
hub = [k for k in range(1, n) if k % 3 == 0]
out = ["#![allow(dead_code)]", ""]
for k in range(n):
    m = nm(k)
    out += [f"pub mod {m} {{", "    use sea_orm::entity::prelude::*;", "    use serde::{Deserialize, Serialize};", "",
            "    #[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize, Deserialize)]",
            f'    #[sea_orm(table_name = "{m}s")]', "    pub struct Model {",
            "        #[sea_orm(primary_key)]", "        pub id: i64,"]
    if k > 0: out.append(f"        pub {nm(k-1)}_id: i64,")
    if k in hub: out.append("        pub hub_id: i64,")
    out += ["        pub name: String,", "        pub slug: String,", '        #[sea_orm(column_type = "Text", nullable)]',
            "        pub body: Option<String>,", "        pub hits: i32,", "        pub active: bool,", "        pub score: f64,",
            "        pub created_at: DateTimeWithTimeZone,", "        pub updated_at: DateTimeWithTimeZone,", "    }", "",
            "    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]", "    pub enum Relation {"]
    rel = []  # (variant, target module, kind, fk col)
    if k > 0: rel.append(("Parent", nm(k-1), "belongs", f"{nm(k-1)}_id"))
    if k + 1 < n: rel.append(("Children", nm(k+1), "many", None))
    if k == 0: rel += [(f"Spokes{h}", nm(h), "many", None) for h in hub]
    if k in hub: rel.append(("Hub", nm(0), "belongs", "hub_id"))
    for v, t, kind, fk in rel:
        if kind == "many":
            out.append(f'        #[sea_orm(has_many = "super::{t}::Entity")]')
        else:
            col = "".join(p.capitalize() for p in fk.split("_"))
            out += ["        #[sea_orm(", f'            belongs_to = "super::{t}::Entity",', f"            from = \"Column::{col}\",",
                    f'            to = "super::{t}::Column::Id"', "        )]"]
        out.append(f"        {v},")
    out += ["    }", ""]
    for v, t, kind, fk in rel:
        out += [f"    impl Related<super::{t}::Entity> for Entity {{", "        fn to() -> RelationDef {", f"            Relation::{v}.def()", "        }", "    }", ""]
    out += ["    impl ActiveModelBehavior for ActiveModel {}", "}", ""]
open("sea/src/lib.rs", "w").write("\n".join(out))
