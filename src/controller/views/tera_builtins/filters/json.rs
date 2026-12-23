//! The `to_json` filter.

use tera::{Error, Kwargs, State, TeraResult, Value};

/// `{{ post.settings | to_json }}` renders the value as JSON text, as Rails'
/// `to_json` does. Rendered into HTML it is escaped like any other text.
///
/// # Errors
///
/// Returns an error if the value has no JSON form, such as a map whose keys
/// are not strings.
// `Kwargs` by value is Tera's `Filter` signature, not a choice.
#[allow(clippy::needless_pass_by_value)]
pub fn to_json(value: &Value, _: Kwargs, _: &State<'_>) -> TeraResult<Value> {
    serde_json::to_string(value)
        .map(Value::from)
        .map_err(|err| Error::message(format!("to_json: {err}")))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_value_is_json_text() {
        let mut tera = tera::Tera::default();
        crate::controller::views::tera_builtins::filters::register_filters(&mut tera);
        tera.add_raw_template("t", "{{ v | to_json }}").unwrap();
        let context = tera::Context::from_serialize(&serde_json::json!({
            "v": { "a": [1, null, "x"], "b": true }
        }))
        .unwrap();

        assert_eq!(
            tera.render("t", &context).unwrap(),
            r#"{"a":[1,null,"x"],"b":true}"#
        );
    }
}
