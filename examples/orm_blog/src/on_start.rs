//! What the app does in `Hooks::after_context`, for the tests of `cargo loco` in production:
//! nothing unless `settings.on_start` names something.

use std::path::Path;

use axum::body::Bytes;
use loco_rs::prelude::*;
use serde::Deserialize;

use crate::{
    jobs::reading_time_job::ReadingTimeJob,
    models::{post::Post, tag::Tag},
};

#[derive(Debug, Default, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub on_start: Vec<Write>,
    /// The app logs what fails and starts all the same.
    #[serde(default)]
    pub handled: bool,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Write {
    Row,
    Job,
    File,
}

pub async fn run(ctx: &AppContext) -> Result<()> {
    if ctx.config.settings.is_none() {
        return Ok(());
    }
    let settings = ctx.settings::<Settings>()?;
    for write in &settings.on_start {
        match (write.run(ctx).await, settings.handled) {
            (Err(err), true) => tracing::warn!(%err, ?write, "left out"),
            (done, _) => done?,
        }
    }
    Ok(())
}

impl Write {
    async fn run(self, ctx: &AppContext) -> Result<()> {
        match self {
            Self::Row => {
                let count = Tag::count().on(&ctx.db).await?;
                Tag::new()
                    .set(Tag::name, format!("Start {count}"))
                    .set(Tag::slug, format!("start-{count}"))
                    .create()
                    .on(&ctx.db)
                    .await?;
            }
            Self::Job => {
                let posts = Post::all().on(&ctx.db).await?;
                ReadingTimeJob::perform_all_later(ctx, &posts).await?;
            }
            Self::File => {
                let content = Bytes::from_static(b"started");
                ctx.storage.upload(Path::new("started"), &content).await?;
            }
        }
        Ok(())
    }
}
