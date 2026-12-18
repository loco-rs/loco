//! Reads `maturity/faults.toml`: the row set the runner covers.
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
#[allow(dead_code)]
pub struct Row {
    pub id: String,
    pub op: String,
    pub e: String,
    pub d: String,
    #[serde(default)]
    pub errors: Vec<String>,
    #[serde(default)]
    pub may_succeed: bool,
    #[serde(default)]
    pub retryable: bool,
    pub state: String,
    #[serde(default)]
    pub outcome_unknown: bool,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Deserialize)]
#[allow(dead_code)]
pub struct Cancel {
    pub id: String,
    pub op: String,
    pub d: String,
    pub state: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Extra {
    pub id: String,
    pub d: Vec<String>,
}

#[derive(Deserialize)]
struct Faults {
    rows: Vec<Row>,
}
#[derive(Deserialize)]
struct Cancellation {
    rows: Vec<Cancel>,
}
#[derive(Deserialize)]
struct File {
    faults: Faults,
    cancellation: Cancellation,
    #[serde(default)]
    extra: Vec<Extra>,
    #[serde(default)]
    meta: Meta,
}
#[derive(Default, Deserialize)]
struct Meta {
    #[serde(default)]
    default_bound_seconds: Option<u64>,
}

pub struct Table {
    pub rows: Vec<Row>,
    pub cancels: Vec<Cancel>,
    pub extras: Vec<Extra>,
    pub bound_seconds: u64,
}

pub fn load(path: &str) -> Table {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let f: File = toml::from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}"));
    Table {
        rows: f.faults.rows,
        cancels: f.cancellation.rows,
        extras: f.extra,
        bound_seconds: f.meta.default_bound_seconds.unwrap_or(10),
    }
}
