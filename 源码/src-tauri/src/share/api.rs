//! 网页端命令白名单：网页发来的 cmd 在这里翻成桌面端同一套 Rust 函数。
//!
//! 只放「看」和「生成」两类。窗口、弹窗、托盘、全局热键这些只有本机才说得通，
//! 一律拒绝 —— 别让一台手机能遥控别人电脑上的窗口。
//!
//! 两条硬规矩（不能只靠前端把按钮藏起来，前端是可以被改的）：
//! 1. **目录只认主机设置**。名单目录、保存目录都由 `settings.json` 决定，
//!    网页端传来的 `root` / `outDir` 一律丢弃，别让一台手机去扫 `C:\Users`。
//! 2. **不写主机配置**。证件类型、映射规则、材料归位这些会改主机文件的命令
//!    全部不在白名单里；共享页上也没有对应入口。
//!
//! 远程生成走 `cardgen::generate_shared`：只写文件，不在主机上聚焦 WPS / Word、
//! 不模拟键盘 —— 别人在手机上点一下，主机上不该突然弹窗、抢焦点。

use serde::Deserialize;
use serde_json::Value;
use std::path::{Path, PathBuf};
use tauri::AppHandle;

use crate::error::{guard, AppError};

type R = Result<Value, (String, String)>;

fn bad(msg: impl Into<String>) -> (String, String) {
    ("BAD".to_string(), msg.into())
}

fn other(e: AppError) -> (String, String) {
    ("OTHER".to_string(), e.to_string())
}

fn val<T: serde::Serialize>(v: T) -> R {
    serde_json::to_value(v).map_err(|e| ("OTHER".to_string(), e.to_string()))
}

fn from_args<T: serde::de::DeserializeOwned>(args: &Value) -> Result<T, (String, String)> {
    serde_json::from_value(args.clone()).map_err(|e| bad(format!("参数不对：{e}")))
}

/// 主机设置里的名单目录。空 / 不存在都直接拒绝，不去猜别的目录。
fn host_root(app: &AppHandle) -> Result<PathBuf, (String, String)> {
    let s = crate::settings::load(app).map_err(other)?;
    let r = s.root_dir.trim();
    if r.is_empty() {
        return Err(bad("主机还没有设置名单目录"));
    }
    let p = PathBuf::from(r);
    if !p.is_dir() {
        return Err(bad("主机上的名单目录不存在"));
    }
    Ok(p)
}

/// 主机设置里的导出目录；空 = 交给程序自己的 data/export。
fn host_export(app: &AppHandle) -> Option<PathBuf> {
    let s = crate::settings::load(app).ok()?;
    let d = s.export_dir.trim();
    if d.is_empty() {
        None
    } else {
        Some(PathBuf::from(d))
    }
}

// ---------------------------------------------------------------- 权限表

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Perm {
    /// 网页端可以调
    Allow,
    /// 命令存在，但只能在主机上执行（会改主机的文件 / 配置 / 窗口）
    HostOnly,
    /// 根本没有这条命令
    Unknown,
}

/// 唯一的一份白名单。dispatch 先过这一关，所以「哪些命令能跑」只有这一处说了算。
pub(crate) fn classify(cmd: &str) -> Perm {
    match cmd {
        // 看
        "app_info" | "load_settings" | "scan_root" | "read_image" | "cardgen_bootstrap"
        | "cardgen_base_types" | "cardgen_missing" => Perm::Allow,
        // 生成（只写导出目录里的 docx）
        "cardgen_generate" => Perm::Allow,

        // 改主机配置 / 动主机文件 / 操纵主机窗口 —— 一条都不放
        "save_settings"
        | "cardgen_save_types"
        | "cardgen_save_mapping"
        | "cardgen_reset_types"
        | "cardgen_import_types"
        | "cardgen_import_mapping"
        | "cardgen_export_types"
        | "cardgen_export_mapping"
        | "cardgen_export_records"
        | "cardgen_parse_types"
        | "intake_plan_reverse"
        | "intake_plan_sequence"
        | "intake_apply"
        | "create_person"
        | "update_person"
        | "delete_person"
        | "add_cert"
        | "rename_cert"
        | "replace_cert"
        | "delete_cert"
        | "plan_normalize"
        | "apply_normalize"
        | "parse_excel"
        | "batch_create"
        | "export_person_template"
        | "open_path"
        | "dlg_open"
        | "dlg_current"
        | "dlg_done"
        | "settings_open"
        | "settings_hide"
        | "mini_open"
        | "mini_hide"
        | "mini_set_person"
        | "mini_state"
        | "hotkeys_apply"
        | "press_combo"
        | "type_person_name"
        | "check_path" => Perm::HostOnly,

        _ => Perm::Unknown,
    }
}

// ---------------------------------------------------------------- 分发

pub async fn dispatch(app: &AppHandle, cmd: &str, args: &Value) -> R {
    match classify(cmd) {
        Perm::HostOnly => return Err(bad("这个操作只能在主机上执行")),
        Perm::Unknown => return Err(bad(format!("网页端不支持这个操作：{cmd}"))),
        Perm::Allow => {}
    }

    match cmd {
        // ---------------------------------------------------------- 基础
        "app_info" => val(crate::commands::app_info(app.clone()).await.map_err(other)?),
        // 设置可以给网页看（界面要配色、默认勾选、名单目录），但口令必须抹掉：
        // 匿名共享时拿到口令就等于拿到永久访问权。
        "load_settings" => {
            let mut s = crate::commands::load_settings(app.clone())
                .await
                .map_err(other)?;
            s.share_password = String::new();
            val(s)
        }
        "scan_root" => {
            let root = host_root(app)?;
            val(
                crate::commands::scan_root(root.to_string_lossy().to_string())
                    .await
                    .map_err(other)?,
            )
        }
        "read_image" => {
            #[derive(Deserialize)]
            struct A {
                path: String,
                #[serde(default = "d_max")]
                max: u32,
            }
            fn d_max() -> u32 {
                1600
            }
            let a: A = from_args(args)?;
            // 和下载接口同一道边界：只允许读名单 / 导出 / 数据目录下的文件
            if !super::shared_file_allowed(app, Path::new(a.path.trim())) {
                return Err(bad("这个位置的图片不允许查看"));
            }
            val(crate::commands::read_image(a.path, a.max)
                .await
                .map_err(other)?)
        }

        // ---------------------------------------------------------- 证件汇编（只读 + 生成）
        "cardgen_bootstrap" => {
            let root = host_root(app)?;
            val(
                crate::commands::cardgen_bootstrap(app.clone(), root.to_string_lossy().to_string())
                    .await
                    .map_err(other)?,
            )
        }
        "cardgen_base_types" => val(
            crate::commands::cardgen_base_types()
                .await
                .map_err(other)?,
        ),
        "cardgen_missing" => {
            #[derive(Deserialize)]
            struct A {
                #[serde(default)]
                dirs: Vec<String>,
                #[serde(default)]
                types: Vec<String>,
            }
            let a: A = from_args(args)?;
            let root = host_root(app)?;
            val(crate::commands::cardgen_missing(
                root.to_string_lossy().to_string(),
                a.dirs,
                a.types,
            )
            .await
            .map_err(other)?)
        }
        "cardgen_generate" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct A {
                #[serde(default)]
                dirs: Vec<String>,
                #[serde(default)]
                types: Vec<String>,
                #[serde(default)]
                rules: Vec<crate::cardgen::MappingRule>,
                opts: crate::cardgen::GenOpts,
            }
            let a: A = from_args(args)?;
            let root = host_root(app)?;
            let out = host_export(app);
            let app2 = app.clone();
            let result = guard(move || {
                crate::cardgen::generate_shared(
                    &app2,
                    &root,
                    &a.dirs,
                    &a.types,
                    &a.rules,
                    &a.opts,
                    out.as_deref(),
                )
            })
            .await
            .map_err(other)?;
            val(result)
        }

        // classify 已经拦过一遍，走到这里只可能是白名单里的命令
        _ => Err(bad(format!("网页端不支持这个操作：{cmd}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 白名单只放「看 + 生成」，写配置和动文件的命令必须全部是 HostOnly。
    #[test]
    fn write_commands_are_host_only() {
        for cmd in [
            "save_settings",
            "cardgen_save_types",
            "cardgen_save_mapping",
            "cardgen_reset_types",
            "cardgen_import_types",
            "cardgen_import_mapping",
            "cardgen_export_types",
            "cardgen_export_mapping",
            "cardgen_export_records",
            "intake_plan_reverse",
            "intake_plan_sequence",
            "intake_apply",
            "create_person",
            "update_person",
            "delete_person",
            "add_cert",
            "rename_cert",
            "replace_cert",
            "delete_cert",
            "plan_normalize",
            "apply_normalize",
            "parse_excel",
            "batch_create",
            "press_combo",
            "type_person_name",
            "open_path",
        ] {
            assert_eq!(classify(cmd), Perm::HostOnly, "{cmd} 不该对网页开放");
        }
    }

    #[test]
    fn read_and_generate_commands_are_allowed() {
        for cmd in [
            "app_info",
            "load_settings",
            "scan_root",
            "read_image",
            "cardgen_bootstrap",
            "cardgen_base_types",
            "cardgen_missing",
            "cardgen_generate",
        ] {
            assert_eq!(classify(cmd), Perm::Allow, "{cmd} 应该对网页开放");
        }
    }

    #[test]
    fn unknown_commands_are_rejected() {
        assert_eq!(classify("rm_rf"), Perm::Unknown);
        assert_eq!(classify(""), Perm::Unknown);
        assert_eq!(classify("CARDGEN_GENERATE"), Perm::Unknown);
    }
}
