use crate::db::{compute_chat_id, VaultDb};
use crate::markdown::{build_teleport_brief, export_vault, mirror_chat_to_dir};
use crate::model::{CapturePayload, Chat, Message, Provider, TeleportTarget};
use crate::parsers::{local_cli, parse_bytes};
use axum::extract::{DefaultBodyLimit, Multipart, Path as AxumPath, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const INDEX_HTML: &str = include_str!("../web/index.html");
const STYLES_CSS: &str = include_str!("../web/styles.css");
const APP_JS: &str = include_str!("../web/app.js");

pub struct AppState {
    pub db: Mutex<VaultDb>,
    pub token: String,
    pub mirror_dir: Option<PathBuf>,
    pub data_dir: PathBuf,
}

pub fn load_or_create_token(data_dir: &Path) -> Result<String, String> {
    std::fs::create_dir_all(data_dir).map_err(|e| format!("create data dir: {e}"))?;
    let token_path = data_dir.join("token");
    if let Ok(existing) = std::fs::read_to_string(&token_path) {
        let trimmed = existing.trim();
        if trimmed.len() >= 32 {
            return Ok(trimmed.to_string());
        }
    }

    let mut hasher = Sha256::new();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    hasher.update(nanos.to_le_bytes());
    hasher.update(std::process::id().to_le_bytes());
    hasher.update(data_dir.to_string_lossy().as_bytes());
    let ptr_addr = (&hasher as *const Sha256) as usize;
    hasher.update(ptr_addr.to_le_bytes());
    let digest = hasher.finalize();

    let mut token = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut token, "{b:02x}");
    }
    std::fs::write(&token_path, &token).map_err(|e| format!("write token: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&token_path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(token)
}

pub fn build_router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/", get(serve_index))
        .route("/styles.css", get(serve_css))
        .route("/app.js", get(serve_js))
        .route("/api/health", get(api_health))
        .route("/api/stats", get(api_stats))
        .route("/api/chats", get(api_list_chats))
        .route("/api/chats/{id}", get(api_get_chat).delete(api_delete_chat))
        .route("/api/search", get(api_search))
        .route("/api/snippets", get(api_snippets))
        .route("/api/capture", post(api_capture).options(api_preflight))
        .route("/api/import", post(api_import))
        .route("/api/sync-local", post(api_sync_local))
        .route("/api/teleport/{id}", post(api_teleport))
        .route("/api/export", post(api_export))
        .route("/api/{*rest}", delete(api_not_found))
        .layer(DefaultBodyLimit::max(256 * 1024 * 1024))
        .with_state(state)
}

fn is_allowed_origin(origin: &str) -> bool {
    let o = origin.trim();
    o.starts_with("http://127.0.0.1:")
        || o == "http://127.0.0.1"
        || o.starts_with("http://localhost:")
        || o == "http://localhost"
        || o.starts_with("chrome-extension://")
        || o.starts_with("moz-extension://")
}

fn check_auth(headers: &HeaderMap, expected_token: &str) -> Result<(), (StatusCode, String)> {
    if let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        if !is_allowed_origin(origin) {
            return Err((StatusCode::FORBIDDEN, "Disallowed Origin".to_string()));
        }
    }
    let auth = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let provided = auth.strip_prefix("Bearer ").unwrap_or("");
    if !constant_time_eq(provided.as_bytes(), expected_token.as_bytes()) {
        return Err((StatusCode::UNAUTHORIZED, "Invalid bearer token".to_string()));
    }
    Ok(())
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn with_cors(headers: &HeaderMap, mut resp: Response) -> Response {
    if let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        if is_allowed_origin(origin) {
            if let Ok(val) = HeaderValue::from_str(origin) {
                resp.headers_mut()
                    .insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, val);
                resp.headers_mut().insert(
                    header::ACCESS_CONTROL_ALLOW_HEADERS,
                    HeaderValue::from_static("Authorization, Content-Type"),
                );
                resp.headers_mut().insert(
                    header::ACCESS_CONTROL_ALLOW_METHODS,
                    HeaderValue::from_static("GET, POST, DELETE, OPTIONS"),
                );
            }
        }
    }
    resp
}

async fn api_preflight(headers: HeaderMap, _method: Method) -> Response {
    if let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        if !is_allowed_origin(origin) {
            return StatusCode::FORBIDDEN.into_response();
        }
    }
    with_cors(&headers, StatusCode::NO_CONTENT.into_response())
}

async fn serve_index(State(state): State<Arc<AppState>>) -> Response {
    let html = INDEX_HTML.replace("__OWNCHAT_TOKEN__", &state.token);
    let mut resp = Html(html).into_response();
    resp.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store, max-age=0"),
    );
    resp.headers_mut()
        .insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    resp
}

async fn serve_css() -> Response {
    let mut resp = STYLES_CSS.into_response();
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/css; charset=utf-8"),
    );
    resp
}

async fn serve_js() -> Response {
    let mut resp = APP_JS.into_response();
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/javascript; charset=utf-8"),
    );
    resp
}

async fn api_health(headers: HeaderMap) -> Response {
    with_cors(
        &headers,
        Json(serde_json::json!({
            "ok": true,
            "version": env!("CARGO_PKG_VERSION")
        }))
        .into_response(),
    )
}

async fn api_stats(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    if let Err((code, msg)) = check_auth(&headers, &state.token) {
        return with_cors(&headers, (code, msg).into_response());
    }
    let db = state.db.lock().expect("db lock");
    match db.stats() {
        Ok(stats) => with_cors(
            &headers,
            Json(serde_json::json!({
                "stats": stats,
                "mirror_dir": state.mirror_dir.as_ref().map(|p| p.display().to_string()),
                "data_dir": state.data_dir.display().to_string()
            }))
            .into_response(),
        ),
        Err(e) => with_cors(
            &headers,
            (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
        ),
    }
}

#[derive(Deserialize)]
struct ListParams {
    provider: Option<String>,
    limit: Option<usize>,
    offset: Option<usize>,
}

async fn api_list_chats(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(params): Query<ListParams>,
) -> Response {
    if let Err((code, msg)) = check_auth(&headers, &state.token) {
        return with_cors(&headers, (code, msg).into_response());
    }
    let provider = params
        .provider
        .as_deref()
        .filter(|s| !s.is_empty() && *s != "all")
        .and_then(|s| Provider::from_str(s).ok());
    let db = state.db.lock().expect("db lock");
    match db.list_chats(
        provider,
        params.limit.unwrap_or(100),
        params.offset.unwrap_or(0),
    ) {
        Ok(chats) => with_cors(&headers, Json(chats).into_response()),
        Err(e) => with_cors(
            &headers,
            (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
        ),
    }
}

async fn api_get_chat(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Response {
    if let Err((code, msg)) = check_auth(&headers, &state.token) {
        return with_cors(&headers, (code, msg).into_response());
    }
    let db = state.db.lock().expect("db lock");
    match db.get_chat(&id) {
        Ok(Some(chat)) => with_cors(&headers, Json(chat).into_response()),
        Ok(None) => with_cors(
            &headers,
            (StatusCode::NOT_FOUND, "Chat not found").into_response(),
        ),
        Err(e) => with_cors(
            &headers,
            (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
        ),
    }
}

async fn api_delete_chat(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Response {
    if let Err((code, msg)) = check_auth(&headers, &state.token) {
        return with_cors(&headers, (code, msg).into_response());
    }
    let db = state.db.lock().expect("db lock");
    match db.delete_chat(&id) {
        Ok(deleted) => with_cors(
            &headers,
            Json(serde_json::json!({ "deleted": deleted })).into_response(),
        ),
        Err(e) => with_cors(
            &headers,
            (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
        ),
    }
}

#[derive(Deserialize)]
struct SearchParams {
    q: Option<String>,
    limit: Option<usize>,
}

async fn api_search(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(params): Query<SearchParams>,
) -> Response {
    if let Err((code, msg)) = check_auth(&headers, &state.token) {
        return with_cors(&headers, (code, msg).into_response());
    }
    let q = params.q.unwrap_or_default();
    let start = Instant::now();
    let db = state.db.lock().expect("db lock");
    match db.search(&q, params.limit.unwrap_or(50)) {
        Ok(hits) => {
            let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
            with_cors(
                &headers,
                Json(serde_json::json!({
                    "hits": hits,
                    "elapsed_ms": (elapsed_ms * 100.0).round() / 100.0
                }))
                .into_response(),
            )
        }
        Err(e) => with_cors(&headers, (StatusCode::BAD_REQUEST, e).into_response()),
    }
}

#[derive(Deserialize)]
struct SnippetParams {
    lang: Option<String>,
    q: Option<String>,
    limit: Option<usize>,
}

async fn api_snippets(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(params): Query<SnippetParams>,
) -> Response {
    if let Err((code, msg)) = check_auth(&headers, &state.token) {
        return with_cors(&headers, (code, msg).into_response());
    }
    let db = state.db.lock().expect("db lock");
    match db.list_snippets(
        params.lang.as_deref(),
        params.q.as_deref(),
        params.limit.unwrap_or(80),
    ) {
        Ok(snips) => with_cors(&headers, Json(snips).into_response()),
        Err(e) => with_cors(
            &headers,
            (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
        ),
    }
}

async fn api_capture(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(payload): Json<CapturePayload>,
) -> Response {
    if let Err((code, msg)) = check_auth(&headers, &state.token) {
        return with_cors(&headers, (code, msg).into_response());
    }
    if payload.messages.is_empty() {
        return with_cors(
            &headers,
            (StatusCode::BAD_REQUEST, "Capture payload has no messages").into_response(),
        );
    }
    let now = Utc::now().timestamp();
    let provider = Provider::from_str(&payload.provider).unwrap_or(Provider::Unknown);
    let messages: Vec<Message> = payload
        .messages
        .into_iter()
        .enumerate()
        .filter(|(_, m)| !m.content.trim().is_empty())
        .map(|(i, m)| Message {
            id: format!("cap-{i}"),
            role: match m.role.to_ascii_lowercase().as_str() {
                "user" | "human" => "user".to_string(),
                "assistant" | "model" => "assistant".to_string(),
                other => other.to_string(),
            },
            content: m.content.trim().to_string(),
            created_at: m.created_at.unwrap_or(now),
            branch_id: Some("main".to_string()),
            parent_id: None,
            attachments: Vec::new(),
        })
        .collect();

    if messages.is_empty() {
        return with_cors(
            &headers,
            (StatusCode::BAD_REQUEST, "All captured messages were empty").into_response(),
        );
    }

    let ext = payload.external_id.or_else(|| payload.source_url.clone());
    let id = compute_chat_id(
        provider,
        ext.as_deref(),
        &payload.title,
        &messages[0].content,
    );
    let chat = Chat {
        id,
        external_id: ext,
        provider,
        title: payload.title,
        source_url: payload.source_url,
        created_at: now,
        updated_at: now,
        messages,
    };

    let saved = {
        let mut db = state.db.lock().expect("db lock");
        match db.upsert_chat(chat) {
            Ok(c) => c,
            Err(e) => {
                return with_cors(
                    &headers,
                    (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
                )
            }
        }
    };

    let mirror_path = state
        .mirror_dir
        .as_ref()
        .and_then(|dir| mirror_chat_to_dir(&saved, dir, false).ok())
        .map(|(p, _)| p.display().to_string());

    with_cors(
        &headers,
        Json(serde_json::json!({
            "saved": true,
            "chat_id": saved.id,
            "message_count": saved.messages.len(),
            "mirror_path": mirror_path
        }))
        .into_response(),
    )
}

async fn api_import(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Response {
    if let Err((code, msg)) = check_auth(&headers, &state.token) {
        return with_cors(&headers, (code, msg).into_response());
    }
    let start = Instant::now();
    let mut imported_chats = 0usize;
    let mut imported_messages = 0usize;

    while let Ok(Some(field)) = multipart.next_field().await {
        let filename = field.file_name().unwrap_or("upload.json").to_string();
        let bytes = match field.bytes().await {
            Ok(b) => b,
            Err(e) => {
                return with_cors(
                    &headers,
                    (StatusCode::BAD_REQUEST, format!("read upload: {e}")).into_response(),
                );
            }
        };
        let parsed = match parse_bytes(&filename, "", &bytes) {
            Ok(c) => c,
            Err(e) => {
                return with_cors(&headers, (StatusCode::BAD_REQUEST, e).into_response());
            }
        };
        let saved = {
            let mut db = state.db.lock().expect("db lock");
            match db.upsert_many(parsed) {
                Ok(v) => v,
                Err(e) => {
                    return with_cors(
                        &headers,
                        (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
                    );
                }
            }
        };
        for c in &saved {
            imported_chats += 1;
            imported_messages += c.messages.len();
            if let Some(dir) = &state.mirror_dir {
                let _ = mirror_chat_to_dir(c, dir, false);
            }
        }
    }

    let elapsed_ms = (start.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
    with_cors(
        &headers,
        Json(serde_json::json!({
            "imported_chats": imported_chats,
            "imported_messages": imported_messages,
            "elapsed_ms": elapsed_ms
        }))
        .into_response(),
    )
}

async fn api_sync_local(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    if let Err((code, msg)) = check_auth(&headers, &state.token) {
        return with_cors(&headers, (code, msg).into_response());
    }
    let discovered = local_cli::discover_local_cli_chats();
    let saved = {
        let mut db = state.db.lock().expect("db lock");
        match db.upsert_many(discovered) {
            Ok(v) => v,
            Err(e) => {
                return with_cors(
                    &headers,
                    (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
                )
            }
        }
    };
    if let Some(dir) = &state.mirror_dir {
        for c in &saved {
            let _ = mirror_chat_to_dir(c, dir, false);
        }
    }
    with_cors(
        &headers,
        Json(serde_json::json!({
            "synced_chats": saved.len(),
            "synced_messages": saved.iter().map(|c| c.messages.len()).sum::<usize>()
        }))
        .into_response(),
    )
}

#[derive(Deserialize)]
struct TeleportRequest {
    target: Option<String>,
    max_chars: Option<usize>,
    redact: Option<bool>,
}

async fn api_teleport(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<TeleportRequest>,
) -> Response {
    if let Err((code, msg)) = check_auth(&headers, &state.token) {
        return with_cors(&headers, (code, msg).into_response());
    }
    let target = req
        .target
        .as_deref()
        .and_then(|s| TeleportTarget::from_str(s).ok())
        .unwrap_or(TeleportTarget::Ide);
    let max_chars = req.max_chars.unwrap_or(24_000);
    let redact = req.redact.unwrap_or(true);

    let db = state.db.lock().expect("db lock");
    let chat = match db.get_chat(&id) {
        Ok(Some(c)) => c,
        Ok(None) => {
            return with_cors(
                &headers,
                (StatusCode::NOT_FOUND, "Chat not found").into_response(),
            )
        }
        Err(e) => {
            return with_cors(
                &headers,
                (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
            )
        }
    };

    let brief = build_teleport_brief(&chat, target, max_chars, redact);
    with_cors(&headers, Json(brief).into_response())
}

#[derive(Deserialize)]
struct ExportRequest {
    out_dir: Option<String>,
    redact: Option<bool>,
}

#[derive(Serialize)]
struct ExportResponse {
    exported_chats: usize,
    redactions: usize,
    out_dir: String,
}

async fn api_export(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<ExportRequest>,
) -> Response {
    if let Err((code, msg)) = check_auth(&headers, &state.token) {
        return with_cors(&headers, (code, msg).into_response());
    }
    let target_dir = req
        .out_dir
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| state.data_dir.join("export-markdown"));
    let redact = req.redact.unwrap_or(true);

    let chats = {
        let db = state.db.lock().expect("db lock");
        match db.all_chats() {
            Ok(c) => c,
            Err(e) => {
                return with_cors(
                    &headers,
                    (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
                )
            }
        }
    };

    match export_vault(&chats, &target_dir, redact) {
        Ok((exported_chats, redactions)) => with_cors(
            &headers,
            Json(ExportResponse {
                exported_chats,
                redactions,
                out_dir: target_dir.display().to_string(),
            })
            .into_response(),
        ),
        Err(e) => with_cors(
            &headers,
            (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
        ),
    }
}

async fn api_not_found() -> StatusCode {
    StatusCode::NOT_FOUND
}
