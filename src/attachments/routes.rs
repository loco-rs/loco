//! The HTTP side of attachments: serving files, and direct uploads in the shape
//! Rails' `activestorage.js` speaks.

use std::{collections::HashMap, time::Duration};

use axum::{
    body::Body,
    extract::{Path, Query, State},
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{
    checksum, new_key, path_of, sanitize_filename,
    service::{matches_declared, Service},
    Attachment, Blob,
};
use crate::{
    app::AppContext,
    controller::{Json, RouteSet},
    orm::prelude::*,
    storage::{drivers::PresignPutOptions, StorageError},
    Error, Result,
};

const PREFIX: &str = "/loco/storage";
/// How long a URL of the storage service, or of a direct upload, works.
const SERVICE_URL_TTL: Duration = Duration::from_mins(5);
/// The largest direct upload accepted by the app's own `PUT` route, which holds
/// the file in memory.
const MAX_DIRECT_UPLOAD: i64 = 100 * 1024 * 1024;

/// The types a browser may show in place; everything else downloads. SVG is
/// left out on purpose: it runs scripts.
const INLINE: &[&str] = &[
    "image/png",
    "image/jpeg",
    "image/gif",
    "image/webp",
    "image/avif",
    "image/bmp",
    "image/tiff",
    "image/vnd.microsoft.icon",
    "application/pdf",
];

/// Types served as `application/octet-stream`, as Rails'
/// `content_types_to_serve_as_binary`. Every type with `script` in its name is
/// one too: see [`safe_content_type`].
const BINARY: &[&str] = &[
    "text/html",
    "image/svg+xml",
    "application/x-shockwave-flash",
    "text/xml",
    "application/xml",
    "application/xhtml+xml",
    "application/mathml+xml",
    "text/cache-manifest",
];

/// `content_type` for the header of an answer, or `application/octet-stream`
/// for one a browser may read as something else.
///
/// The header is a list to a browser and its last type counts, so
/// `application/pdf;x,text/html` would be shown as a page. A script's type
/// lets a file run as one, also when the answer is a download.
pub(super) fn safe_content_type(content_type: &str) -> &str {
    const OCTET_STREAM: &str = "application/octet-stream";
    let essence = essence(content_type);
    let risky = content_type.contains(',')
        || essence.contains("script")
        || BINARY.contains(&essence.as_str());
    if risky || HeaderValue::from_str(content_type).is_err() {
        OCTET_STREAM
    } else {
        content_type
    }
}

/// `text/html` of `Text/HTML; charset=utf-8`.
fn essence(content_type: &str) -> String {
    content_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
}

/// Draws the routes that serve attached files:
///
/// ```rust,ignore (needs an app)
/// pub fn draw(routes: &mut RouteSet) {
///     loco_rs::attachments::routes(routes);
/// }
/// ```
pub fn routes(routes: &mut RouteSet) {
    routes.scope(PREFIX, |storage| {
        storage
            .get("/blobs/{token}/{filename}", show_blob)
            .name("loco_blob");
        storage
            .get("/attachments/{token}", show_attachment)
            .name("loco_attachment");
    });
}

/// Draws the routes that let a browser upload before the form is submitted:
/// `POST /loco/storage/direct_uploads` answers where to `PUT` the file and the
/// `signed_id` to submit instead of it.
///
/// Anyone who reaches the `POST` can store files, so draw them behind the
/// app's authentication:
///
/// ```rust,ignore (needs an app)
/// routes.scope("/", |signed_in| {
///     signed_in.layer(require_user);
///     loco_rs::attachments::direct_upload_routes(signed_in);
/// });
/// ```
///
/// With forgery protection in token mode, exempt `/loco/storage/disk`: that
/// `PUT` is authorized by its own signed URL.
pub fn direct_upload_routes(routes: &mut RouteSet) {
    routes.scope(PREFIX, |storage| {
        storage
            .post("/direct_uploads", create_direct_upload)
            .name("loco_direct_uploads");
        storage.put("/disk/{token}", disk_upload).name("loco_disk");
    });
}

fn not_mounted(error: &Error) -> Error {
    Error::string(&format!(
        "{error}; draw them with `loco_rs::attachments::routes(routes)` in `src/routes.rs`"
    ))
}

pub fn blob_path(ctx: &AppContext, signed_id: &str, filename: &str) -> Result<String> {
    ctx.path(show_blob, [("token", signed_id), ("filename", filename)])
        .map_err(|e| not_mounted(&e))
}

pub fn attachment_path(ctx: &AppContext, token: &str) -> Result<String> {
    ctx.path(show_attachment, [("token", token)])
        .map_err(|e| not_mounted(&e))
}

async fn show_blob(
    State(ctx): State<AppContext>,
    Path((signed_id, _filename)): Path<(String, String)>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Response> {
    let id = Service::of(&ctx)
        .verify_serve(&signed_id)?
        .ok_or(Error::NotFound)?;
    let blob = Blob::filter(Blob::id.eq(Id::new(id)))
        .first()
        .await?
        .ok_or(Error::NotFound)?;
    let download = query.get("disposition").is_some_and(|d| d == "attachment");
    serve(&ctx, blob, download).await
}

async fn show_attachment(
    State(ctx): State<AppContext>,
    Path(token): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Response> {
    let (record_type, record_id, name) = Service::of(&ctx)
        .verify_slot(&token)?
        .ok_or(Error::NotFound)?;
    let blob_id = Attachment::filter(Attachment::record_type.eq(record_type))
        .filter(Attachment::record_id.eq(record_id))
        .filter(Attachment::name.eq(name))
        .order(Attachment::id.desc())
        .first()
        .await?
        .ok_or(Error::NotFound)?
        .blob_id;
    let blob = Blob::filter(Blob::id.eq(blob_id))
        .first()
        .await?
        .ok_or(Error::NotFound)?;
    // To the blob's own URL, which names the file. Not cached: the next
    // request must see a replaced file.
    let mut url = blob.url(&ctx)?;
    if query.get("disposition").is_some_and(|d| d == "attachment") {
        url.push_str("?disposition=attachment");
    }
    Ok((
        StatusCode::FOUND,
        [
            (header::LOCATION, url),
            (header::CACHE_CONTROL, "private, no-cache".to_string()),
        ],
    )
        .into_response())
}

/// `filename="..."; filename*=UTF-8''...` (RFC 6266).
fn disposition(kind: &str, filename: &str) -> String {
    use std::fmt::Write as _;
    let ascii: String = filename
        .chars()
        .map(|c| {
            if c.is_ascii_graphic() && !matches!(c, '"' | '\\') || c == ' ' {
                c
            } else {
                '?'
            }
        })
        .collect();
    let mut encoded = String::new();
    for byte in filename.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(char::from(byte));
        } else {
            // Writing to a `String` cannot fail.
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    format!("{kind}; filename=\"{ascii}\"; filename*=UTF-8''{encoded}")
}

/// The blob's file: a redirect to the storage service for an image, else
/// streamed through the app with safe headers.
async fn serve(ctx: &AppContext, blob: Blob, download: bool) -> Result<Response> {
    let content_type = safe_content_type(
        blob.content_type
            .as_deref()
            .unwrap_or("application/octet-stream"),
    );
    let essence = essence(content_type);
    let inline = !download && INLINE.contains(&essence.as_str());
    let path = path_of(&blob.storage_key);

    // Only images are sent to the service: a browser recognizes them whatever
    // type the service stored, which it does not for the other inline types.
    if inline && essence.starts_with("image/") {
        match ctx.storage.presign_get(&path, SERVICE_URL_TTL).await {
            Ok(request) => {
                return Ok((
                    StatusCode::FOUND,
                    [
                        (header::LOCATION, request.url()),
                        (header::CACHE_CONTROL, "private, no-cache".to_string()),
                    ],
                )
                    .into_response());
            }
            Err(error) if unsupported(&error) => {}
            Err(error) => return Err(error.into()),
        }
    }

    if !ctx.storage.exists(&path).await? {
        return Err(Error::NotFound);
    }
    let stream = ctx.storage.download_stream(&path).await?;
    // A type shown in place goes out alone, without what the uploader added.
    let served_as = if inline { &essence } else { content_type };
    let value = |text: &str| {
        HeaderValue::from_str(text)
            .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream"))
    };
    let mut response = stream.into_body().into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, value(served_as));
    headers.insert(header::CONTENT_LENGTH, HeaderValue::from(blob.byte_size));
    headers.insert(
        header::CONTENT_DISPOSITION,
        value(&disposition(
            if inline { "inline" } else { "attachment" },
            &blob.filename,
        )),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=3600"),
    );
    Ok(response)
}

/// Whether the driver cannot presign at all, as opposed to failing to.
fn unsupported(error: &StorageError) -> bool {
    match error {
        #[cfg(loco_opendal)]
        StorageError::Store(error) => error.kind() == opendal::ErrorKind::Unsupported,
        // What `StoreDriver`'s default methods answer.
        StorageError::Any(error) => error.to_string().contains("is not supported"),
        _ => false,
    }
}

#[derive(Debug, Deserialize)]
struct DirectUpload {
    blob: DeclaredBlob,
}

#[derive(Debug, Deserialize)]
struct DeclaredBlob {
    filename: String,
    byte_size: i64,
    checksum: String,
    #[serde(default)]
    content_type: Option<String>,
}

#[derive(Debug, Serialize)]
struct Target {
    url: String,
    headers: HashMap<String, String>,
}

async fn create_direct_upload(
    State(ctx): State<AppContext>,
    Json(params): Json<DirectUpload>,
) -> Result<Response> {
    let declared = params.blob;
    if declared.byte_size < 0 {
        return Err(Error::BadRequest("`byte_size` is negative".to_string()));
    }
    let content_type = declared
        .content_type
        // The storage service may serve the file itself, with this type.
        .filter(|t| !t.is_empty() && !t.contains(',') && HeaderValue::from_str(t).is_ok())
        .unwrap_or_else(|| "application/octet-stream".to_string());
    let filename = sanitize_filename(&declared.filename);
    let key = new_key();
    let service = Service::of(&ctx);

    let options = PresignPutOptions {
        content_type: Some(content_type.clone()),
    };
    let presigned = match ctx
        .storage
        .presign_put(&path_of(&key), SERVICE_URL_TTL, options)
        .await
    {
        Ok(request) => Some(request),
        Err(error) if unsupported(&error) => None,
        Err(error) => return Err(error.into()),
    };
    if presigned.is_none() && declared.byte_size > MAX_DIRECT_UPLOAD {
        return Err(Error::BadRequest("the file is too large".to_string()));
    }

    let blob = Blob::new()
        .set(Blob::storage_key, key)
        .set(Blob::filename, filename)
        .set(Blob::content_type, Some(content_type.clone()))
        .set(Blob::byte_size, declared.byte_size)
        .set(Blob::checksum, Some(declared.checksum))
        .create()
        .await?;

    let target = if let Some(request) = presigned {
        Target {
            url: request.url(),
            headers: request
                .headers
                .iter()
                .filter_map(|(name, value)| {
                    Some((name.to_string(), value.to_str().ok()?.to_string()))
                })
                .collect(),
        }
    } else {
        let token = service.sign_upload(*blob.id.get(), SERVICE_URL_TTL)?;
        Target {
            url: ctx
                .path(disk_upload, [("token", token.as_str())])
                .map_err(|e| not_mounted(&e))?,
            headers: HashMap::from([("content-type".to_string(), content_type)]),
        }
    };

    Ok(axum::Json(json!({
        "id": blob.id,
        "key": blob.storage_key,
        "filename": blob.filename,
        "content_type": blob.content_type,
        "byte_size": blob.byte_size,
        "checksum": blob.checksum,
        "signed_id": service.sign_blob(*blob.id.get())?,
        "direct_upload": target,
    }))
    .into_response())
}

/// Rails' disk service `PUT`: takes exactly the file that was declared, once.
async fn disk_upload(
    State(ctx): State<AppContext>,
    Path(token): Path<String>,
    body: Body,
) -> Result<Response> {
    let service = Service::of(&ctx);
    let id = service.verify_upload(&token)?.ok_or(Error::NotFound)?;
    let blob = Blob::filter(Blob::id.eq(Id::new(id)))
        .first()
        .await?
        .ok_or(Error::NotFound)?;
    let already_used = || Error::BadRequest("this upload was already used".to_string());
    if Attachment::filter(Attachment::blob_id.eq(blob.id))
        .exists()
        .await?
        || ctx.storage.exists(&path_of(&blob.storage_key)).await?
    {
        return Err(already_used());
    }
    let mismatch = || Error::BadRequest("the file does not match what was declared".to_string());
    // Read as the raw body, so the declared size is the limit, not the app's
    // `limit_payload`.
    let limit = usize::try_from(blob.byte_size.min(MAX_DIRECT_UPLOAD)).map_err(|_| mismatch())?;
    let data = axum::body::to_bytes(body, limit)
        .await
        .map_err(|_| mismatch())?;
    if !matches_declared(&blob, &data) {
        tracing::debug!(expected = ?blob.checksum, got = checksum(&data), "direct upload mismatch");
        return Err(mismatch());
    }
    service.upload(&blob.storage_key, &data).await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}
