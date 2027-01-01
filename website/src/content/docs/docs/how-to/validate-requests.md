---
title: Validate requests
description: Validate JSON, form, and query-string payloads with the Valid extractor, check rules against the database, and return field-by-field errors.
sidebar:
  order: 11
---

**Goal:** reject bad input before your handler body runs, and answer with a field-by-field error body.

This assumes a working controller — see [Add a controller](/docs/how-to/add-controller) if you need one first. `Valid`, `ValidWith`, `ValidateWith`, `Rules` and `Invalid` are in `loco_rs::prelude`.

## 1. Define the validated type

Derive `validator::Validate`:

```rust
use loco_rs::prelude::*;
use serde::Deserialize;

#[derive(FilteredDebug, Deserialize, Validate)]
pub struct CreateNote {
    #[validate(length(min = 3, message = "title must be at least 3 characters"))]
    pub title: String,
    #[validate(email(message = "is not an email"))]
    pub email: String,
}
```

## 2. Wrap the extractor in `Valid`

```rust
use loco_rs::prelude::*;

#[debug_handler]
pub async fn create(
    State(_ctx): State<AppContext>,
    Valid(Json(params)): Valid<Json<CreateNote>>,
) -> Result<Response> {
    // `params` passed every rule
    format::json(params.title)
}
```

The inner extractor decides where the data comes from:

| Extractor | Reads |
|---|---|
| `Valid<Json<T>>` | an `application/json` body |
| `Valid<Form<T>>` | an `application/x-www-form-urlencoded` body (the query string on `GET`) |
| `Valid<Query<T>>` | the URL query string |

## 3. Rules that need the database

A `validator` attribute is synchronous and cannot see the database. For "this title is taken" or "that author exists", implement `ValidateWith` and extract with `ValidWith`. Each rule takes the same condition you would pass to `Model::filter`:

```rust
use loco_rs::prelude::*;
use serde::Deserialize;

use crate::models::{post::Post, user::User};

#[derive(FilteredDebug, Deserialize, Validate)]
pub struct CreatePost {
    #[validate(length(min = 3))]
    pub title: String,
    pub author_id: i64,
}

impl ValidateWith for CreatePost {
    async fn validate_with(&self, rules: &mut Rules<'_>) -> Result<()> {
        rules.unique("title", Post::title.eq(self.title.clone())).await?;
        rules.exists("author_id", User::id.eq(Id::new(self.author_id))).await?;
        Ok(())
    }
}

#[debug_handler]
pub async fn create(
    State(_ctx): State<AppContext>,
    ValidWith(Json(params)): ValidWith<Json<CreatePost>>,
) -> Result<Response> {
    // every rule passed
    format::json(params.title)
}
```

The `validator` rules run first, and the database rules only when those pass. For an update, exclude the row itself with `Rules::unique_except`; the id comes from the path, so build the rules in the handler:

```rust
pub async fn update(
    State(ctx): State<AppContext>,
    Path(id): Path<Id<Post>>,
    Valid(Json(params)): Valid<Json<CreatePost>>,
) -> Result<Response> {
    let mut rules = Rules::new(&ctx.db);
    rules
        .unique_except("title", Post::title.eq(params.title.clone()), Post::id.eq(id))
        .await?;
    rules.finish()?;
    // every rule passed
    format::json(params.title)
}
```

`unique` is a courtesy to the caller, not a guarantee: two requests can both pass it. Keep the unique index. The request that loses the race gets `409 Conflict` from the insert.

## 4. What the client sees on failure

`errors.validation_response` in `config/<env>.yaml` picks the response. The default is `unprocessable_entity`:

```yaml
errors:
  validation_response: unprocessable_entity
```

```json
{
  "error": "unprocessable_entity",
  "description": "Validation failed",
  "errors": {
    "title": ["title must be at least 3 characters"],
    "email": ["is not an email"]
  }
}
```

with status `422`. An app upgraded from 1.x that wants the old answer sets `validation_response: bad_request` (`legacy` is accepted too); the status is then `400` and the body is the 1.x one:

```json
{
  "errors": {
    "title": [
      { "code": "length", "message": "title must be at least 3 characters", "params": { "min": 3, "value": "ab" } }
    ]
  }
}
```

`ModelError::Validation` from a model's `Validatable` answers with the same shape in each mode. A body that cannot be parsed at all (bad JSON, a missing field) is not a validation failure and keeps axum's status, with [an error that says so](/docs/reference/errors#refused-requests) and no `errors`. In development the answer also has `debug.exception`, which says why (``missing field `title` ``).

To name a missing field to the client, let the struct accept its absence and make a rule refuse it:

```rust
#[derive(FilteredDebug, Deserialize, Validate)]
pub struct CreateNote {
    #[serde(default)]
    #[validate(length(min = 1, message = "can't be blank"))]
    pub title: String,
    #[validate(required(message = "can't be blank"))]
    pub position: Option<i32>,
}
```

`{}` is then a validation failure, with `title` and `position` in `errors`. A value of the wrong type (`"position": "first"`) is still refused while parsing, without a name; to answer that yourself, take `Result<Valid<Json<CreateNote>>, Invalid>` and match `Invalid::Body(err)`.

A rule without a `message` answers in Rails' words: `is too short (minimum is 3 characters)`, `is invalid`, `can't be blank`, `must be less than or equal to 5`. A custom rule without one answers with its code.

### HTML forms

Take the extractor as a `Result` and flash the rejection instead of answering JSON (needs the `auth` feature):

```rust
async fn create(
    session: Session,
    form: Result<Valid<Form<CreateNote>>, Invalid>,
) -> Result<Response> {
    let Valid(Form(params)) = match form {
        Ok(valid) => valid,
        Err(invalid) => {
            return format::render().session(invalid.flash(session)?)?.redirect("/notes/new")
        }
    };
    // save the note
    format::redirect(&format!("/notes?title={}", params.title))
}
```

An empty input is `""`, not a missing field, so a nullable number or date in the struct needs `#[serde(default, deserialize_with = "form::blank_as_none")]` (`use loco_rs::controller::form`). The module also reads a `datetime-local` input and JSON typed in a textarea; `generate scaffold` writes the attributes for you.

The next page reads the messages with `field_errors(name="title")` and the submitted values with `old(name="title")`.

## Validate without the `validator` crate

Implement `ValidatorTrait` directly for full control — useful if a rule doesn't fit `validator`'s derive macros:

```rust
use loco_rs::prelude::*;
use loco_rs::validation::{ModelValidationErrors, ValidationError, ValidatorTrait};
use std::collections::{BTreeMap, HashMap};

#[derive(FilteredDebug, serde::Deserialize)]
pub struct CustomParams {
    pub name: String,
}

impl ValidatorTrait for CustomParams {
    fn validate(&self) -> Result<(), ModelValidationErrors> {
        if self.name.len() < 5 {
            let mut errors: BTreeMap<String, Vec<ValidationError>> = BTreeMap::new();
            let mut params: HashMap<String, serde_json::Value> = HashMap::new();
            params.insert("min".to_string(), serde_json::json!(5));
            errors.insert(
                "name".to_string(),
                vec![ValidationError { code: "length".to_string(), message: None, params }],
            );
            return Err(ModelValidationErrors { errors });
        }
        Ok(())
    }
}
```

`ValidationError` has three fields: `code: String`, `message: Option<String>`, `params: HashMap<String, serde_json::Value>`. Empty `params` are omitted from the JSON automatically. Any type implementing `ValidatorTrait` works inside `Valid` and `ValidWith` — the extractor doesn't care whether validation came from the `validator` crate or your own impl.

## Verify

```sh
curl -s -X POST localhost:5150/api/notes -H 'content-type: application/json' -d '{"title":"ab","email":"bad"}'
# {"error":"unprocessable_entity","description":"Validation failed","errors":{"email":[...],"title":[...]}}
```

## Next

- [Handle errors](/docs/how-to/handle-errors) — the full error → status map and `CustomError`
- [Respond with different formats](/docs/how-to/respond-formats)
