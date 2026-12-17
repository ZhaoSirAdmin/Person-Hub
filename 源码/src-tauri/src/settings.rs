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

/// 启动后默认进人员列表（老配置没有这个字段也按这个走，行为不变）
fn default_start_view() -> String {
    "list".to_string()
}

// ---------------------------------------------------------------- 功能模块（照 V1.0 的「应用管理」）

/// 全部功能模块 id，顺序就是导航里的默认顺序。
/// 前四个是本项目原有的界面，后七个是从 V1.0 挪过来的工具。
pub const MODULE_IDS: [&str; 11] = [
    "gen",      // 证件处理
    "sequence", // 照片分类
    "list",     // 人员名单
    "reverse",  // 反向匹配
    "scan",     // 文件扫描
    "folder",   // 文件夹创建
    "outline",  // 大纲读取
    "sheets",   // 表名读取
    "compare",  // 列对比
    "split",    // 分列
    "newline",  // 换行替换
];

/// 分组背景最多几组
pub const MAX_NAV_GROUPS: usize = 6;

// ---------------------------------------------------------------- 人员名单表格列

/// 人员名单表格的全部列 id（与前端 lib/listColumns.ts 保持一致）
pub const LIST_COLUMN_IDS: [&str; 8] = [
    "name",      // 姓名（锁死必显）
    "certs",     // 证件（数量 + 清单）
    "certCount", // 证件数量
    "certTypes", // 证件清单
    "idCard",    // 身份证号
    "dirName",   // 文件夹名
    "updated",   // 更新日期
    "actions",   // 操作
];

/// 不能隐藏的列（姓名是行标识）
pub const LIST_LOCKED_COLUMNS: [&str; 1] = ["name"];

fn default_list_columns() -> Vec<String> {
    // 默认顺序：原来的五列在前，多出来的三列排在后面（默认藏着）
    [
        "name",
        "certs",
        "idCard",
        "updated",
        "actions",
        "certCount",
        "certTypes",
        "dirName",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

fn default_list_hidden() -> Vec<String> {
    vec![
        "certCount".to_string(),
        "certTypes".to_string(),
        "dirName".to_string(),
    ]
}

fn default_app_order() -> Vec<String> {
    MODULE_IDS.iter().map(|s| s.to_string()).collect()
}

fn default_group_styles() -> Vec<String> {
    vec!["accent".into(), "slate".into()]
}

/// 模块默认归组：证件/人员类在组 0，工具类在组 1
fn default_app_groups() -> std::collections::BTreeMap<String, u32> {
    let mut m = std::collections::BTreeMap::new();
    for id in MODULE_IDS {
        let g = if matches!(id, "gen" | "sequence" | "list" | "reverse") {
            0
        } else {
            1
        };
        m.insert(id.to_string(), g);
    }
    m
}

/// 传入的模块 id 是否是我们认识的
pub fn known_module(id: &str) -> bool {
    MODULE_IDS.contains(&id)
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
    /// 常用名单目录：在设置里切过的目录按先后记着（最多 8 个），点一下就能切回去
    /// （只记路径，不动磁盘上的文件夹）
    #[serde(default)]
    pub root_recent: Vec<String>,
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
    /// 启动后默认打开哪个界面：list 人员列表 / sequence 照片分类 / reverse 反向匹配 / gen 证件处理
    #[serde(default = "default_start_view")]
    pub start_view: String,
    /// 接着上次关掉时的界面（开着时 start_view 只在上次没记录的情况下兜底）
    #[serde(default)]
    pub remember_view: bool,
    /// 上次关掉时停在哪个界面，取值同 start_view
    #[serde(default = "default_start_view")]
    pub last_view: String,
    /// 常驻后台：关掉主窗时缩到托盘，而不是退出程序
    #[serde(default)]
    pub run_in_background: bool,
    /// 唤出主界面的全局快捷键（空 = 不启用）
    #[serde(default)]
    pub hotkey_main: String,
    /// 呼出 / 收起「换行替换」桌面小窗的全局快捷键（空 = 不启用）
    #[serde(default)]
    pub hotkey_newline: String,
    /// 开机自动启动（写 HKCU\Software\Microsoft\Windows\CurrentVersion\Run）
    #[serde(default)]
    pub auto_start: bool,
    /// 功能模块在导航里的顺序（存的是模块 id；没列到的按默认顺序补在后面）
    #[serde(default = "default_app_order")]
    pub app_order: Vec<String>,
    /// 被隐藏的模块 id（设置里可以关掉不常用的）
    #[serde(default)]
    pub app_hidden: Vec<String>,
    /// 模块 → 属于第几组（0 起算）
    #[serde(default = "default_app_groups")]
    pub app_groups: std::collections::BTreeMap<String, u32>,
    /// 每组的背景方案 id（theme.css 里的 --ng-hue 映射）；长度决定有几个分组
    #[serde(default = "default_group_styles")]
    pub group_styles: Vec<String>,
    /// 人员名单表格的列顺序（列 id，没列到的按默认顺序补在后面）
    #[serde(default = "default_list_columns")]
    pub list_columns: Vec<String>,
    /// 人员名单表格里被隐藏的列 id（姓名列永远不在里面）
    #[serde(default = "default_list_hidden")]
    pub list_hidden: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: 1,
            root_dir: String::new(),
            root_recent: Vec::new(),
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
            start_view: default_start_view(),
            remember_view: false,
            last_view: default_start_view(),
            run_in_background: false,
            hotkey_main: String::new(),
            hotkey_newline: String::new(),
            auto_start: false,
            app_order: default_app_order(),
            app_hidden: Vec::new(),
            app_groups: default_app_groups(),
            group_styles: default_group_styles(),
            list_columns: default_list_columns(),
            list_hidden: default_list_hidden(),
        }
    }
}

fn file_path(app: &tauri::AppHandle) -> AppResult<std::path::PathBuf> {
    Ok(sub_dir(app, "settings")?.join("settings.json"))
}

/// 合法的分组背景方案 id（与前端 navGroups.ts 保持一致）
const GROUP_STYLE_IDS: [&str; 9] = [
    "accent", "sky", "teal", "emerald", "amber", "violet", "rose", "slate", "theme",
];

/// 读进来的配置可能是手改过 / 旧版本存的：这里统一洗干净再用。
///
/// - app_order：剔掉不认识的 id，去重，再把漏掉的模块按默认顺序补到末尾
/// - app_hidden：只留认识的 id
/// - group_styles：空 → 默认两组；不认识的 id → 岩石灰；最多 MAX_NAV_GROUPS 组
/// - app_groups：组号夹到 [0, 组数-1]，不认识的模块按默认归组
/// - start_view / last_view：不认识的界面 → 人员名单
pub fn sanitize(s: &mut Settings) {
    // 分组：先定组数，因为组号要按它夹
    if s.group_styles.is_empty() {
        s.group_styles = default_group_styles();
    }
    s.group_styles.retain(|id| GROUP_STYLE_IDS.contains(&id.as_str()));
    if s.group_styles.is_empty() {
        s.group_styles = default_group_styles();
    }
    s.group_styles.truncate(MAX_NAV_GROUPS);
    let groups = s.group_styles.len() as u32;

    // 顺序：认识的才留，漏掉的补后面
    let mut order: Vec<String> = Vec::with_capacity(MODULE_IDS.len());
    for id in s.app_order.iter() {
        if known_module(id) && !order.contains(id) {
            order.push(id.clone());
        }
    }
    for id in MODULE_IDS {
        if !order.iter().any(|x| x == id) {
            order.push(id.to_string());
        }
    }
    s.app_order = order;

    s.app_hidden.retain(|id| known_module(id));
    s.app_hidden.sort();
    s.app_hidden.dedup();

    let defaults = default_app_groups();
    s.app_groups.retain(|id, _| known_module(id));
    for id in MODULE_IDS {
        let g = s
            .app_groups
            .get(id)
            .copied()
            .or_else(|| defaults.get(id).copied())
            .unwrap_or(0);
        s.app_groups.insert(id.to_string(), g.min(groups - 1));
    }

    if !known_module(&s.start_view) {
        s.start_view = default_start_view();
    }
    if !known_module(&s.last_view) {
        s.last_view = default_start_view();
    }

    // 人员名单表格列：认识的才留、去重，漏掉的按默认顺序补；隐藏列表去掉锁死列（姓名）
    let mut cols: Vec<String> = Vec::with_capacity(LIST_COLUMN_IDS.len());
    for id in s.list_columns.iter() {
        if LIST_COLUMN_IDS.contains(&id.as_str()) && !cols.contains(id) {
            cols.push(id.clone());
        }
    }
    for id in default_list_columns() {
        if !cols.iter().any(|x| x == &id) {
            cols.push(id);
        }
    }
    s.list_columns = cols;

    let mut hidden: Vec<String> = Vec::new();
    for id in s.list_hidden.iter() {
        if LIST_COLUMN_IDS.contains(&id.as_str())
            && !LIST_LOCKED_COLUMNS.contains(&id.as_str())
            && !hidden.contains(id)
        {
            hidden.push(id.clone());
        }
    }
    s.list_hidden = hidden;
}

pub fn load(app: &tauri::AppHandle) -> AppResult<Settings> {
    let p = file_path(app)?;
    if !p.is_file() {
        return Ok(Settings::default());
    }
    let bytes = std::fs::read(&p).map_err(AppError::Io)?;
    match serde_json::from_slice::<Settings>(&bytes) {
        Ok(mut s) => {
            sanitize(&mut s);
            Ok(s)
        }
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
