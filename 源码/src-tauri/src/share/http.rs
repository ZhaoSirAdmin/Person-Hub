//! 共享服务的 HTTP 路由：登录、命令转发、静态网页、文件下载。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

use super::ShareState;

// build.rs 生成：把 ../dist 的前端文件编进二进制，网页端直接从内存取
include!(concat!(env!("OUT_DIR"), "/web_assets.rs"));

pub fn router(state: Arc<ShareState>) -> Router {
    Router::new()
        .route("/api/ping", get(ping))
        .route("/api/login", post(login))
        .route("/api/invoke", post(invoke))
        .route("/api/download", get(download))
        .route("/", get(index))
        .fallback(get(static_or_index))
        .with_state(state)
}

fn authorized(state: &ShareState, headers: &HeaderMap) -> bool {
    if state.allow_anonymous {
        return true;
    }
    let Some(token) = headers.get("x-zj-token").and_then(|v| v.to_str().ok()) else {
        return false;
    };
    let now = super::now_secs();
    let mut tokens = state.tokens.lock().unwrap();
    tokens.retain(|_, exp| *exp > now);
    tokens.contains_key(token)
}

fn unauthorized() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({
            "ok": false,
            "error": { "code": "AUTH", "message": "登录已失效，请重新输入访问口令" }
        })),
    )
        .into_response()
}

// ---------------------------------------------------------------- 基础接口

async fn ping(State(state): State<Arc<ShareState>>) -> Response {
    Json(json!({
        "ok": true,
        "name": "证件管家",
        "version": env!("CARGO_PKG_VERSION"),
        "loginRequired": !state.allow_anonymous,
    }))
    .into_response()
}

async fn login(State(state): State<Arc<ShareState>>, Json(body): Json<Value>) -> Response {
    let now = super::now_secs();
    if !state.allow_anonymous {
        {
            let mut f = state.login_fail.lock().unwrap();
            if f.0 >= 5 && now < f.1 {
                return (
                    StatusCode::TOO_MANY_REQUESTS,
                    Json(json!({
                        "ok": false,
                        "error": { "code": "AUTH", "message": format!("试错太多次，请 {} 秒后再试", f.1 - now) }
                    })),
                )
                    .into_response();
            }
            if now >= f.1 {
                *f = (0, 0);
            }
        }
        let given = body.get("password").and_then(|v| v.as_str()).unwrap_or("");
        if !super::password_matches(given, &state.password) {
            let mut f = state.login_fail.lock().unwrap();
            f.0 += 1;
            if f.0 >= 5 {
                f.1 = now + 30;
            }
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({
                    "ok": false,
                    "error": { "code": "AUTH", "message": "访问口令不正确" }
                })),
            )
                .into_response();
        }
    }
    *state.login_fail.lock().unwrap() = (0, 0);
    let token = super::random_token();
    state
        .tokens
        .lock()
        .unwrap()
        .insert(token.clone(), now + super::TOKEN_TTL_SECS);
    Json(json!({ "ok": true, "data": { "token": token } })).into_response()
}

async fn invoke(State(state): State<Arc<ShareState>>, headers: HeaderMap, body: Bytes) -> Response {
    if !authorized(&state, &headers) {
        return unauthorized();
    }
    let Ok(req) = serde_json::from_slice::<Value>(&body) else {
        return bad_request("请求格式不对");
    };
    let cmd = req.get("cmd").and_then(|v| v.as_str()).unwrap_or("");
    if cmd.is_empty() {
        return bad_request("缺少 cmd");
    }
    let args = req.get("args").cloned().unwrap_or_else(|| json!({}));
    match super::api::dispatch(&state.app, cmd, &args).await {
        Ok(data) => Json(json!({ "ok": true, "data": data })).into_response(),
        Err((code, message)) => Json(json!({
            "ok": false,
            "error": { "code": code, "message": message }
        }))
        .into_response(),
    }
}

fn bad_request(msg: &str) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "ok": false, "error": { "code": "BAD", "message": msg } })),
    )
        .into_response()
}

// ---------------------------------------------------------------- 下载

#[derive(Deserialize)]
struct DownloadQuery {
    path: String,
}

/// 只让下载「数据目录」和「名单目录」下的文件，别把整台机器变成下载站
fn download_allowed(state: &ShareState, path: &Path) -> bool {
    let Ok(settings) = crate::settings::load(&state.app) else {
        return false;
    };
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(p) = crate::paths::data_root(&state.app) {
        roots.push(p);
    }
    if !settings.root_dir.trim().is_empty() {
        roots.push(PathBuf::from(settings.root_dir.trim()));
    }
    if !settings.export_dir.trim().is_empty() {
        roots.push(PathBuf::from(settings.export_dir.trim()));
    }
    let Ok(target) = std::fs::canonicalize(path) else {
        return false;
    };
    roots.iter().any(|root| {
        std::fs::canonicalize(root)
            .map(|r| target == r || target.starts_with(&r))
            .unwrap_or(false)
    })
}

async fn download(
    State(state): State<Arc<ShareState>>,
    headers: HeaderMap,
    Query(q): Query<DownloadQuery>,
) -> Response {
    if !authorized(&state, &headers) {
        return unauthorized();
    }
    let path = PathBuf::from(q.path.trim());
    if !path.is_file() {
        return (StatusCode::NOT_FOUND, "文件不见了").into_response();
    }
    if !download_allowed(&state, &path) {
        return (StatusCode::FORBIDDEN, "这个位置的文件不允许下载").into_response();
    }
    let Ok(bytes) = std::fs::read(&path) else {
        return (StatusCode::INTERNAL_SERVER_ERROR, "读文件失败").into_response();
    };
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "download".into());
    let encoded = percent_encode(&name);
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, mime_of(&name).to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename*=UTF-8''{encoded}"),
            ),
        ],
        bytes,
    )
        .into_response()
}

fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

// ---------------------------------------------------------------- 静态网页

fn mime_of(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "map" => "application/json; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn asset_bytes(path: &str) -> Option<&'static [u8]> {
    let key = path.trim_start_matches('/');
    let key = if key.is_empty() { "index.html" } else { key };
    WEB_ASSETS
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(_, bytes)| *bytes)
}

fn serve(name: &str) -> Response {
    match asset_bytes(name) {
        Some(bytes) => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, mime_of(name))],
            bytes,
        )
            .into_response(),
        None => (StatusCode::NOT_FOUND, "not found").into_response(),
    }
}

async fn index() -> Response {
    serve("index.html")
}

/// /assets/xxx 直接给；认不出来的路径退回 index.html（前端是单页应用，路由在浏览器里）
async fn static_or_index(uri: axum::http::Uri) -> Response {
    let path = uri.path();
    if path.starts_with("/api/") {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    }
    if asset_bytes(path).is_some() {
        return serve(path);
    }
    serve("index.html")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 前端 dist 有没有真的编进二进制（没编进去，手机打开就是 404）
    #[test]
    fn web_assets_embedded() {
        assert!(
            WEB_ASSETS.len() > 2,
            "dist 没被编进来，先 pnpm build 再编译：{:?}",
            WEB_ASSETS.iter().map(|(n, _)| *n).collect::<Vec<_>>()
        );
        assert!(asset_bytes("/").is_some(), "没有 index.html");
        assert!(asset_bytes("/index.html").is_some());
        assert!(WEB_ASSETS.iter().any(|(n, _)| n.starts_with("assets/")));
    }

    #[test]
    fn mime_by_extension() {
        assert!(mime_of("a.js").starts_with("text/javascript"));
        assert!(mime_of("a.CSS").starts_with("text/css"));
        assert_eq!(mime_of("a.bin"), "application/octet-stream");
    }

    /// 中文文件名要按 RFC 5987 编码，不然手机下载下来的文件名是乱码
    #[test]
    fn percent_encoding_keeps_ascii() {
        assert_eq!(percent_encode("abc-1.2_x~"), "abc-1.2_x~");
        assert_eq!(percent_encode("文件1.docx"), "%E6%96%87%E4%BB%B61.docx");
    }
}
