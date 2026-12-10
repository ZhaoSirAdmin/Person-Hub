use crate::error::{AppError, AppResult};
use crate::paths::sub_dir;
use crate::util::write_atomic;
use serde::{Deserialize, Serialize};

fn default_version() -> u32 {
    1
}
fn default_true() -> bool {
    true
}
fn default_align_setting() -> String {
    "center".to_string()
}

fn default_title_name() -> String {
    "ctrl+1".to_string()
}

fn default_title_cert() -> String {
    "ctrl+2".to_string()
}

fn default_hotkey_insert() -> String {
    "ctrl+alt+n".to_string()
}

fn default_hotkey_mini() -> String {
    "ctrl+alt+m".to_string()
}

/// 顶部统计默认三项都显示
fn default_stat_items() -> Vec<String> {
    vec!["people".into(), "certs".into(), "issue".into()]
}

/// 侧栏默认只按「保安员证」拆有/无两项
fn default_side_certs() -> Vec<String> {
    vec!["保安员证".to_string()]
}

fn default_share_port() -> u16 {
    crate::share::DEFAULT_PORT
}

fn default_theme() -> String {
    "night".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowState {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default = "default_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub root_dir: String,
    /// 列表里身份证号打码显示（默认开，截图/投屏不外泄）
    #[serde(default = "default_true")]
    pub mask_id: bool,
    #[serde(default)]
    pub window: Option<WindowState>,
    /// 配色方案（theme.css 的 data-theme）：night / ink / graphite / forest / sand / ocean
    #[serde(default = "default_theme")]
    pub theme: String,
    /// 证件汇编存到哪；空 = 用程序自己的 data/export
    #[serde(default)]
    pub export_dir: String,
    /// 照片分类/反向匹配落到哪；空 = 名单目录
    #[serde(default)]
    pub intake_dest: String,
    /// 三个模块打开时默认勾选的证件类型；空 = 一个都不勾
    #[serde(default)]
    pub default_cert_types: Vec<String>,
    /// 把当前人员姓名打进文档的全局快捷键，如 ctrl+alt+n
    #[serde(default = "default_hotkey_insert")]
    pub hotkey_insert: String,
    /// 显示/收起录入小窗的全局快捷键
    #[serde(default = "default_hotkey_mini")]
    pub hotkey_mini: String,
    /// 启用快捷键绑定：关掉就不注册「插入姓名」那条热键
    #[serde(default = "default_true")]
    pub hotkey_bind: bool,
    /// 证件表格对齐：center / left / right
    #[serde(default = "default_align_setting")]
    pub doc_align: String,
    /// 生成文档后，姓名标题要套的键（发给 WPS/Word，如 ctrl+1）
    #[serde(default = "default_title_name")]
    pub title_key_name: String,
    /// 生成文档后，证件名标题要套的键（如 ctrl+2）
    #[serde(default = "default_title_cert")]
    pub title_key_cert: String,
    /// 侧栏显示「缺身份证」这一项
    #[serde(default = "default_true")]
    pub side_missing: bool,
    /// 侧栏显示「命名 / 号码异常」这一项
    #[serde(default = "default_true")]
    pub side_issue: bool,
    /// 侧栏按哪些证件生成「有X / 无X」两项；空 = 一个都不显示（「全部人员」永远在）
    #[serde(default = "default_side_certs")]
    pub side_cert_types: Vec<String>,
    /// 顶部统计显示哪几项：people 人员 / certs 证件 / issue 异常（空 = 一条都不显示）
    #[serde(default = "default_stat_items")]
    pub stat_items: Vec<String>,
    /// 局域网共享：开着才监听端口
    #[serde(default)]
    pub share_enabled: bool,
    /// 共享端口（默认 18765）
    #[serde(default = "default_share_port")]
    pub share_port: u16,
    /// 网页端访问口令
    #[serde(default)]
    pub share_password: String,
    /// 允许不输口令直接进（只适合内网自己人）
    #[serde(default)]
    pub share_allow_anonymous: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: 1,
            root_dir: String::new(),
            mask_id: true,
            window: None,
            theme: default_theme(),
            export_dir: String::new(),
            intake_dest: String::new(),
            default_cert_types: Vec::new(),
            hotkey_insert: default_hotkey_insert(),
            hotkey_mini: default_hotkey_mini(),
            hotkey_bind: true,
            doc_align: default_align_setting(),
            title_key_name: default_title_name(),
            title_key_cert: default_title_cert(),
            side_missing: true,
            side_issue: true,
            side_cert_types: default_side_certs(),
            stat_items: default_stat_items(),
            share_enabled: false,
            share_port: default_share_port(),
            share_password: String::new(),
            share_allow_anonymous: false,
        }
    }
}

fn file_path(app: &tauri::AppHandle) -> AppResult<std::path::PathBuf> {
    Ok(sub_dir(app, "settings")?.join("settings.json"))
}

pub fn load(app: &tauri::AppHandle) -> AppResult<Settings> {
    let p = file_path(app)?;
    if !p.is_file() {
        return Ok(Settings::default());
    }
    let bytes = std::fs::read(&p).map_err(AppError::Io)?;
    match serde_json::from_slice::<Settings>(&bytes) {
        Ok(s) => Ok(s),
        Err(e) => {
            // 坏掉的配置先留个尸体再回默认，别直接覆盖掉，用户还能捞回路径
            let bad = p.with_extension("json.bad");
            let _ = std::fs::rename(&p, &bad);
            crate::log::line(
                app,
                "WARN",
                &format!("settings.json 解析失败，已回退默认值（原文件备份为 settings.json.bad）：{e}"),
            );
            Ok(Settings::default())
        }
    }
}

pub fn save(app: &tauri::AppHandle, s: &Settings) -> AppResult<()> {
    let p = file_path(app)?;
    let bytes = serde_json::to_vec_pretty(s)
        .map_err(|e| AppError::Other(format!("序列化配置失败：{e}")))?;
    write_atomic(&p, &bytes).map_err(AppError::Io)
}
