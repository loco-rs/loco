#!/bin/bash
# usage: edit.sh <app> <scenario> <n>
S=/tmp/claude-0/s/837519712543/scratchpad/dl
app=$1; sc=$2; n=$3
cd $S/$app
case $sc in
 handler)
  sed -i '/tracing::debug!(run = /d' src/controllers/posts.rs
  sed -i -E "0,/^async fn index.*\{\$/s//&\n    tracing::debug!(run = $n);/" src/controllers/posts.rs ;;
 comment)
  sed -i '/^\/\/ dl run /d' src/models/posts.rs
  sed -i "1i // dl run $n" src/models/posts.rs ;;
 view)
  if [ $((n%2)) = 1 ]; then sed -i 's/name: user.name.clone(),/name: user.name.to_owned(),/' src/views/auth.rs
  else sed -i 's/name: user.name.to_owned(),/name: user.name.clone(),/' src/views/auth.rs; fi ;;
 template)
  echo "<!-- dl run $n -->" >> src/mailers/auth/welcome/html.t ;;
 addcol)
  if [ $app = c2 ]; then
   f=src/migrations/m20261216_00000${n}_add_views${n}_to_posts.rs
   cat > $f <<EOT
use loco_rs::orm::migrate::prelude::*;

pub struct Migration;

impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.add_column("posts", "views$n", |c| {
            c.integer().null();
        });
    }
}
EOT
   sed -i "s|    // inject-above|    m20261216_00000${n}_add_views${n}_to_posts,\n    // inject-above|" src/migrations/mod.rs
   sed -i -E "0,/^    pub published_at: Option<Timestamp>,/s//&\n    pub views$n: Option<i32>,/" src/models/posts.rs
  else
   f=migration/src/m20261216_00000${n}_add_views${n}_to_posts.rs
   cat > $f <<EOT
use loco_rs::schema::*;
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        add_column(m, "posts", "views$n", ColType::IntegerNull).await?;
        Ok(())
    }

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        remove_column(m, "posts", "views$n").await?;
        Ok(())
    }
}
EOT
   sed -i "s|^pub struct Migrator;|mod m20261216_00000${n}_add_views${n}_to_posts;\npub struct Migrator;|" migration/src/lib.rs
   sed -i "s|            // inject-above|            Box::new(m20261216_00000${n}_add_views${n}_to_posts::Migration),\n            // inject-above|" migration/src/lib.rs
   sed -i -E "0,/^    pub published_at: .*,/s//&\n    pub views$n: Option<i32>,/" src/models/_entities/posts.rs
  fi ;;
esac
