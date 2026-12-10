//! 局域网共享：内嵌 HTTP 服务 + 访问口令 + 命令转发。
//!
//! 设计照搬原《人员管理系统》：
//! - 只有开了共享才监听端口；网页端用口令换一枚 12 小时的令牌。
//! - 网页端的请求走 `/api/invoke`，复用桌面端同一套 Rust 逻辑（不是另写一份）。
//! - 网页就是前端那份 dist，编进二进制直接从内存发，不用带一堆静态文件。

use std::collections::HashMap;
use std::net::{TcpListener, UdpSocket};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::AppHandle;

mod api;
mod http;

pub const DEFAULT_PORT: u16 = 18765;
const TOKEN_TTL_SECS: u64 = 12 * 3600;

pub struct ShareState {
    pub app: AppHandle,
    pub port: u16,
    pub password: String,
    pub allow_anonymous: bool,
    pub tokens: Mutex<HashMap<String, u64>>,
    pub login_fail: Mutex<(u32, u64)>,
}

struct RunningServer {
    state: Arc<ShareState>,
    shutdown: Option<tokio::sync::oneshot::Sender<()>>,
    handle: Option<std::thread::JoinHandle<()>>,
}

static RUNNING: OnceLock<Mutex<Option<RunningServer>>> = OnceLock::new();

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct ShareStatus {
    pub running: bool,
    pub port: u16,
    pub urls: Vec<String>,
    pub allow_anonymous: bool,
}

fn running_slot() -> &'static Mutex<Option<RunningServer>> {
    RUNNING.get_or_init(|| Mutex::new(None))
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

// ---------------------------------------------------------------- 令牌 / 口令

pub(crate) fn random_token() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 16];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// 定长比较，避免按字符提前返回泄露口令长度
pub(crate) fn password_matches(given: &str, expected: &str) -> bool {
    if expected.is_empty() || given.len() != expected.len() {
        return false;
    }
    given
        .bytes()
        .zip(expected.bytes())
        .fold(0u8, |acc, (a, b)| acc | (a ^ b))
        == 0
}

// ---------------------------------------------------------------- 服务启停

pub fn is_running() -> bool {
    running_slot().lock().unwrap().is_some()
}

/// 拿本机的局域网 IP：只让系统选一次出口网卡，不真的发包
pub fn lan_ips() -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(socket) = UdpSocket::bind("0.0.0.0:0") {
        if socket.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = socket.local_addr() {
                let ip = addr.ip().to_string();
                if ip != "0.0.0.0" && ip != "127.0.0.1" {
                    out.push(ip);
                }
            }
        }
    }
    out.push("127.0.0.1".to_string());
    out
}

pub fn urls_for(port: u16) -> Vec<String> {
    lan_ips()
        .into_iter()
        .map(|ip| format!("http://{ip}:{port}"))
        .collect()
}

pub fn start(
    app: AppHandle,
    port: u16,
    password: String,
    allow_anonymous: bool,
) -> Result<(), String> {
    stop();
    let listener = TcpListener::bind(("0.0.0.0", port))
        .map_err(|e| format!("端口 {port} 被占用或无法监听：{e}"))?;
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("初始化共享端口失败：{e}"))?;

    let state = Arc::new(ShareState {
        app: app.clone(),
        port,
        password,
        allow_anonymous,
        tokens: Mutex::new(HashMap::new()),
        login_fail: Mutex::new((0, 0)),
    });
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let server_state = state.clone();
    let handle = std::thread::Builder::new()
        .name("zj-share".to_string())
        .spawn(move || {
            let rt = match tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(e) => {
                    crate::log::line(&server_state.app, "ERROR", &format!("创建共享运行时失败：{e}"));
                    return;
                }
            };
            rt.block_on(async move {
                let listener = match tokio::net::TcpListener::from_std(listener) {
                    Ok(l) => l,
                    Err(e) => {
                        crate::log::line(
                            &server_state.app,
                            "ERROR",
                            &format!("初始化共享监听失败：{e}"),
                        );
                        return;
                    }
                };
                let router = http::router(server_state.clone());
                if let Err(e) = axum::serve(listener, router)
                    .with_graceful_shutdown(async move {
                        let _ = rx.await;
                    })
                    .await
                {
                    crate::log::line(&server_state.app, "ERROR", &format!("共享服务退出：{e}"));
                }
            });
        })
        .map_err(|e| format!("启动共享线程失败：{e}"))?;

    *running_slot().lock().unwrap() = Some(RunningServer {
        state,
        shutdown: Some(tx),
        handle: Some(handle),
    });
    crate::log::line(&app, "INFO", &format!("局域网共享已启动，端口 {port}"));
    Ok(())
}

pub fn stop() {
    let server = { running_slot().lock().unwrap().take() };
    if let Some(mut server) = server {
        if let Some(tx) = server.shutdown.take() {
            let _ = tx.send(());
        }
        // 最多等 2 秒，别把设置窗口卡住
        if let Some(handle) = server.handle.take() {
            let (tx, rx) = std::sync::mpsc::channel::<()>();
            std::thread::spawn(move || {
                let _ = handle.join();
                let _ = tx.send(());
            });
            let _ = rx.recv_timeout(std::time::Duration::from_secs(2));
        }
        crate::log::line(&server.state.app, "INFO", "局域网共享已停止");
    }
}

pub fn status(app: &AppHandle) -> ShareStatus {
    let guard = running_slot().lock().unwrap();
    if let Some(server) = guard.as_ref() {
        ShareStatus {
            running: true,
            port: server.state.port,
            urls: urls_for(server.state.port),
            allow_anonymous: server.state.allow_anonymous,
        }
    } else {
        let settings = crate::settings::load(app).unwrap_or_default();
        ShareStatus {
            running: false,
            port: settings.share_port,
            urls: Vec::new(),
            allow_anonymous: settings.share_allow_anonymous,
        }
    }
}

/// 开了机就按设置自启（口令为空又没允许匿名时跳过，避免开门揖盗）
pub fn auto_start(app: &AppHandle) {
    let Ok(s) = crate::settings::load(app) else {
        return;
    };
    if !s.share_enabled {
        return;
    }
    if s.share_password.trim().is_empty() && !s.share_allow_anonymous {
        crate::log::line(
            app,
            "WARN",
            "局域网共享未启动：没设访问口令，也没允许无口令访问",
        );
        return;
    }
    if let Err(e) = start(
        app.clone(),
        s.share_port,
        s.share_password.clone(),
        s.share_allow_anonymous,
    ) {
        crate::log::line(app, "ERROR", &format!("启动局域网共享失败：{e}"));
    }
}

// ---------------------------------------------------------------- Tauri 命令

#[tauri::command]
pub fn share_get_status(app: AppHandle) -> ShareStatus {
    status(&app)
}

#[tauri::command]
pub fn share_apply(
    app: AppHandle,
    enabled: bool,
    port: u16,
    password: String,
    allow_anonymous: bool,
) -> Result<ShareStatus, String> {
    let password = password.trim().to_string();
    if enabled && !allow_anonymous && password.is_empty() {
        return Err("请先设一个访问口令，或勾选「允许无口令访问」".into());
    }
    // 只有真要去监听时才校验端口：关共享时端口填错了也得能停
    if enabled && !(1024..=65535).contains(&port) {
        return Err("端口要在 1024-65535 之间".into());
    }

    // 先落盘，再启停：这样崩了下次启动也照旧
    let mut s = crate::settings::load(&app).map_err(|e| e.to_string())?;
    s.share_enabled = enabled;
    s.share_port = port;
    s.share_password = password.clone();
    s.share_allow_anonymous = allow_anonymous;
    crate::settings::save(&app, &s).map_err(|e| e.to_string())?;

    if enabled {
        start(app.clone(), port, password, allow_anonymous)?;
    } else {
        stop();
    }
    Ok(status(&app))
}
