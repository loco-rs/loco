---
title: Attach files to records
description: has_one_attached and has_many_attached, like Rails' Active Storage.
sidebar:
  order: 29
---

Goal: give a record an avatar or photos, without path columns or upload code of your own. Files go to [`ctx.storage`](/docs/how-to/configure-storage); without a `storage:` block in the config every upload fails.

## 1. Set up once

```sh
cargo loco generate attachments
cargo loco db migrate
```

This writes the migration for the `loco_blobs` and `loco_attachments` tables and adds `loco_rs::attachments::routes(routes)` to `src/routes.rs`, which serves the files.

## 2. Declare the attachment

```rust
#[model(crate = loco_rs::orm, timestamps)]
#[has_one_attached(avatar)]
#[has_many_attached(photos)]
pub struct User {
    pub id: Id<User>,
    pub name: String,
}
```

## 3. Take an upload

```rust
use loco_rs::{attachments::Upload, prelude::*};

use crate::models::user::User;

pub async fn avatar(Path(id): Path<Id<User>>, mut form: axum::extract::Multipart) -> Result<Response> {
    let user = User::find(id).await?;
    while let Some(field) = form.next_field().await? {
        if field.name() == Some("avatar") {
            user.avatar().attach(Upload::from_field(field).await?).await?;
        }
    }
    format::empty()
}
```

A form over the [body limit](/docs/reference/middleware) answers `413`, any other form that cannot be read `400`.

`Upload::new("cat.png", bytes)` and `Upload::from_path(path)` build one without a form. On a `has_one`, `attach` replaces the file; on a `has_many`, it adds one.

## 4. Show and remove files

```rust
if user.avatar().attached().await? {
    let src = user.avatar().url(&ctx)?;   // no query: safe in a list
}
for photo in user.photos().blobs().await? {
    let href = photo.url(&ctx)?;
}
user.avatar().purge().await?;
```

`user.avatar().url(&ctx)` names the slot, not the file: it answers `302` with the address of the file attached at that moment, and `404` when there is none. `photo.url(&ctx)`, on a blob, is the address of that one file and answers with its bytes, or with a `302` to the storage service for an image when the service signs its own URLs. A browser follows the redirect; a request test sees the `302` and reads the `location` header.

Images and PDFs are shown in the browser, anything else is a download. HTML, SVG, scripts and a type with a comma in it are sent as `application/octet-stream`, so an uploaded file never runs on the app's own address.

A URL is signed and does not expire: whoever has it and may reach the route can read the file. The log shows it as `[FILTERED]`. The generator draws the route outside `allow_unauthenticated`, so in a new app with sign-in a visitor who is not signed in gets `401`. For files anyone with the URL may read, move `loco_rs::attachments::routes(routes)` into an `allow_unauthenticated` block. `destroy` purges a record's attachments; `delete` and `delete_all` run no callbacks, so they purge nothing. A model with a `#[soft_delete]` column keeps its files when it is destroyed, since the row can come back; call `purge()` yourself when they should go.

To learn which records of a page have a file, read the attachments of all of them in one query. `record_type` holds the table name, not the model's name as in Rails, and `record_id` the key as text:

```rust
use loco_rs::attachments::Attachment;

let ids: Vec<String> = users.iter().map(|user| user.id.to_string()).collect();
let with_avatar: Vec<String> = Attachment::filter(Attachment::record_type.eq("users"))
    .filter(Attachment::name.eq("avatar"))
    .filter(Attachment::record_id.in_list(ids))
    .pluck(Attachment::record_id)
    .await?;
```

## 5. Upload from the browser

To send files straight to storage, draw the direct upload routes in `src/routes.rs`; they answer in the shape `activestorage.js` speaks. Anyone who reaches their `POST` can store files, so draw them behind your authentication:

```rust
routes.scope("/", |signed_in| {
    signed_in.layer(RequireAuthentication);
    loco_rs::attachments::direct_upload_routes(signed_in);
});
```

With forgery protection in token mode, exempt `/loco/storage/disk`: that `PUT` is signed by its own URL.

The form then posts the blob's signed id, and `user.avatar().attach(signed_id)` takes it. Blobs uploaded and never attached are removed by `loco_rs::attachments::purge_unattached(older_than)`; run it from a [task](/docs/how-to/write-task).
