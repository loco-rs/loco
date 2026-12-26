//! `/_loco/jobs`: the queued jobs, on the queries behind
//! `cargo loco jobs list` and `jobs show`.
//!
//! It shows job arguments and errors, so it answers only in the development
//! environment; everywhere else it is a 404.

use std::fmt::Write;

use axum::extract::{Path, Query, State};
use serde::Deserialize;

use super::{format, RouteSet};
use crate::{
    app::AppContext,
    bgworker::{inspect::JobView, JobFilter, JobStatus},
    environment::Environment,
    Error, Result,
};

/// How many jobs the list shows.
const LIMIT: usize = 100;

#[derive(Debug, Default, Deserialize)]
pub struct Filter {
    queue: Option<String>,
    status: Option<String>,
}

fn development_only(ctx: &AppContext) -> Result<()> {
    if ctx.environment == Environment::Development {
        Ok(())
    } else {
        Err(Error::NotFound)
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn page(title: &str, body: &str) -> String {
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" \
         content=\"width=device-width, initial-scale=1\"><title>{title}</title><style>\
         body{{font-family:system-ui,sans-serif;margin:2rem;color:#1a1a1a}}\
         table{{border-collapse:collapse;width:100%}}\
         td,th{{border-bottom:1px solid #ddd;padding:.4rem .6rem;text-align:left;vertical-align:top}}\
         pre{{background:#f5f5f5;padding:1rem;overflow:auto;white-space:pre-wrap}}\
         </style></head><body>{body}</body></html>",
        title = escape(title),
    )
}

/// `GET /_loco/jobs`, filtered by `?queue=` and `?status=`.
///
/// # Errors
///
/// Not found outside development; an error when the queue cannot be read.
pub async fn index(
    State(ctx): State<AppContext>,
    Query(filter): Query<Filter>,
) -> Result<axum::response::Response> {
    development_only(&ctx)?;
    let Some(queue) = &ctx.queue_provider else {
        return format::html(&page("Jobs", "<h1>Jobs</h1><p>No queue is configured.</p>"));
    };
    let chosen = filter.status.as_deref().filter(|s| !s.is_empty());
    let status = chosen
        .map(|s| s.parse::<JobStatus>().map_err(Error::BadRequest))
        .transpose()?;
    let name = filter.queue.as_deref().filter(|q| !q.is_empty());
    let jobs = queue
        .list_jobs(&JobFilter {
            queue: name.map(str::to_string),
            status: status.map(|s| vec![s]),
            limit: Some(LIMIT),
            ..JobFilter::default()
        })
        .await?;

    let mut options = String::from("<option value=\"\">any status</option>");
    for status in ["queued", "processing", "completed", "failed", "cancelled"] {
        let selected = if chosen == Some(status) {
            " selected"
        } else {
            ""
        };
        let _ = write!(options, "<option{selected}>{status}</option>");
    }
    let mut body = format!(
        "<h1>Jobs</h1><form><input name=\"queue\" placeholder=\"queue\" value=\"{}\"> \
         <select name=\"status\">{options}</select> <button>Filter</button></form>",
        escape(name.unwrap_or_default())
    );
    body.push_str(
        "<table><tr><th>Id</th><th>Name</th><th>Queue</th><th>Status</th><th>Attempts</th>\
         <th>Created</th><th>Error</th></tr>",
    );
    for job in jobs.iter().map(JobView::from) {
        let _ = write!(
            body,
            "<tr><td><a href=\"jobs/{id}\">{id}</a></td><td>{}</td><td>{}</td><td>{}</td>\
             <td>{}</td><td>{}</td><td>{}</td></tr>",
            escape(&job.name),
            escape(&job.queue),
            job.status,
            job.attempts,
            job.created_at
                .map_or_else(String::new, |t| t.format("%F %T").to_string()),
            escape(&job.error_line(80)),
            id = escape(&job.id),
        );
    }
    body.push_str("</table>");
    if jobs.is_empty() {
        body.push_str("<p>No jobs.</p>");
    }
    format::html(&page("Jobs", &body))
}

/// `GET /_loco/jobs/{id}`: one job.
///
/// # Errors
///
/// Not found outside development or when there is no such job.
pub async fn show(
    State(ctx): State<AppContext>,
    Path(id): Path<String>,
) -> Result<axum::response::Response> {
    development_only(&ctx)?;
    let Some(queue) = &ctx.queue_provider else {
        return Err(Error::NotFound);
    };
    let job = queue.get_job(&id).await?.ok_or(Error::NotFound)?;
    let job = JobView::from(&job);
    let mut body = format!(
        "<p><a href=\"../jobs\">All jobs</a></p><h1>{}</h1><table>",
        escape(&job.name)
    );
    for (label, value) in [
        ("Id", job.id.clone()),
        ("Queue", job.queue.clone()),
        ("Status", job.status.to_string()),
        ("Attempts", job.attempts.to_string()),
        ("Priority", job.priority.to_string()),
        ("Tags", job.tags.join(", ")),
        ("Run at", job.run_at.to_rfc3339()),
        ("Request", job.request_id.clone().unwrap_or_default()),
    ] {
        let _ = write!(body, "<tr><th>{label}</th><td>{}</td></tr>", escape(&value));
    }
    let args = serde_json::to_string_pretty(&job.args)?;
    let _ = write!(
        body,
        "</table><h2>Arguments</h2><pre>{}</pre>",
        escape(&args)
    );
    for (title, text) in [
        ("Last error", &job.last_error),
        ("Backtrace", &job.backtrace),
    ] {
        if let Some(text) = text {
            let _ = write!(body, "<h2>{title}</h2><pre>{}</pre>", escape(text));
        }
    }
    format::html(&page(&job.name, &body))
}

/// Draws the dashboard; the boot does, unless the app has a route at the same
/// path.
pub fn draw(routes: &mut RouteSet) {
    routes.get("/_loco/jobs", index).name("loco_jobs");
    routes.get("/_loco/jobs/{id}", show).name("loco_job");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_markup() {
        assert_eq!(
            escape("<a href='x'>&\"</a>"),
            "&lt;a href=&#39;x&#39;&gt;&amp;&quot;&lt;/a&gt;"
        );
    }

    #[tokio::test]
    async fn is_not_found_outside_development() {
        let mut ctx = crate::tests_cfg::app::get_app_context().await;
        ctx.environment = Environment::Production;
        assert!(matches!(development_only(&ctx), Err(Error::NotFound)));
        ctx.environment = Environment::Development;
        assert!(development_only(&ctx).is_ok());
    }
}
