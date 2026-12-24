use crate::models::report::Report;

#[derive(serde::Serialize)]
pub struct ReportView {
    pub name: String,
}

impl ReportView {
    pub fn new(report: &Report) -> Self {
        Self {
            name: report.name.clone(),
        }
    }
}
