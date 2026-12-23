use ts_rs::TS;

#[derive(serde::Serialize, serde::Deserialize, TS)]
{%- if settings.asset and settings.asset.kind in ["client", "inertia"] %}
#[ts(export, export_to = "../frontend/src/bindings/")]
{%- endif %}
pub struct ApiError {
    pub code: String,
    pub message: String,
    #[ts(type = "unknown")]
    pub details: Option<serde_json::Value>,
}
