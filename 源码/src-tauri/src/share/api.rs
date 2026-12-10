//! 网页端命令白名单：网页发来的 cmd 在这里翻成桌面端同一套 Rust 函数。
//!
//! 只放「看」和「生成」两类。窗口、弹窗、托盘、全局热键这些只有本机才说得通，
//! 一律拒绝 —— 别让一台手机能遥控别人电脑上的窗口。

use serde::Deserialize;
use serde_json::{json, Value};
use tauri::AppHandle;

use crate::error::AppError;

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

pub async fn dispatch(app: &AppHandle, cmd: &str, args: &Value) -> R {
    match cmd {
        // ---------------------------------------------------------- 基础
        "app_info" => val(crate::commands::app_info(app.clone()).await.map_err(other)?),
        "load_settings" => val(
            crate::commands::load_settings(app.clone())
                .await
                .map_err(other)?,
        ),
        "save_settings" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct A {
                settings: crate::settings::Settings,
            }
            let a: A = from_args(args)?;
            crate::commands::save_settings(app.clone(), a.settings)
                .await
                .map_err(other)?;
            Ok(json!(null))
        }
        "scan_root" => {
            #[derive(Deserialize)]
            struct A {
                root: String,
            }
            let a: A = from_args(args)?;
            val(crate::commands::scan_root(a.root).await.map_err(other)?)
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
            val(crate::commands::read_image(a.path, a.max)
                .await
                .map_err(other)?)
        }

        // ---------------------------------------------------------- 证件汇编
        "cardgen_bootstrap" => {
            #[derive(Deserialize)]
            struct A {
                root: String,
            }
            let a: A = from_args(args)?;
            val(crate::commands::cardgen_bootstrap(app.clone(), a.root)
                .await
                .map_err(other)?)
        }
        "cardgen_base_types" => val(
            crate::commands::cardgen_base_types()
                .await
                .map_err(other)?,
        ),
        "cardgen_save_types" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct A {
                types: Vec<crate::cardgen::CertType>,
            }
            let a: A = from_args(args)?;
            crate::commands::cardgen_save_types(app.clone(), a.types)
                .await
                .map_err(other)?;
            Ok(json!(null))
        }
        "cardgen_save_mapping" => {
            #[derive(Deserialize)]
            struct A {
                rules: Vec<crate::cardgen::MappingRule>,
            }
            let a: A = from_args(args)?;
            crate::commands::cardgen_save_mapping(app.clone(), a.rules)
                .await
                .map_err(other)?;
            Ok(json!(null))
        }
        "cardgen_missing" => {
            #[derive(Deserialize)]
            struct A {
                root: String,
                #[serde(default)]
                dirs: Vec<String>,
                #[serde(default)]
                types: Vec<String>,
            }
            let a: A = from_args(args)?;
            val(crate::commands::cardgen_missing(a.root, a.dirs, a.types)
                .await
                .map_err(other)?)
        }
        "cardgen_generate" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct A {
                root: String,
                #[serde(default)]
                dirs: Vec<String>,
                #[serde(default)]
                types: Vec<String>,
                #[serde(default)]
                rules: Vec<crate::cardgen::MappingRule>,
                opts: crate::cardgen::GenOpts,
                #[serde(default)]
                out_dir: Option<String>,
            }
            let a: A = from_args(args)?;
            val(crate::commands::cardgen_generate(
                app.clone(),
                a.root,
                a.dirs,
                a.types,
                a.rules,
                a.opts,
                a.out_dir,
            )
            .await
            .map_err(other)?)
        }

        // ---------------------------------------------------------- 材料归位
        "intake_plan_reverse" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct A {
                root: String,
                #[serde(default)]
                dest: String,
                src_dir: String,
                #[serde(default)]
                default_type: String,
                #[serde(default)]
                format: String,
                #[serde(default)]
                files: Vec<String>,
            }
            let a: A = from_args(args)?;
            val(crate::commands::intake_plan_reverse(
                a.root, a.dest, a.src_dir, a.default_type, a.format, a.files,
            )
            .await
            .map_err(other)?)
        }
        "intake_plan_sequence" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct A {
                root: String,
                #[serde(default)]
                dest: String,
                src_dir: String,
                #[serde(default)]
                dirs: Vec<String>,
                #[serde(default)]
                types: Vec<String>,
                #[serde(default)]
                people: Vec<String>,
                #[serde(default)]
                format: String,
                #[serde(default)]
                files: Vec<String>,
            }
            let a: A = from_args(args)?;
            val(crate::commands::intake_plan_sequence(
                a.root, a.dest, a.src_dir, a.dirs, a.types, a.people, a.format, a.files,
            )
            .await
            .map_err(other)?)
        }
        "intake_apply" => {
            #[derive(Deserialize)]
            struct A {
                root: String,
                items: Vec<crate::intake::IntakeItem>,
                opts: crate::intake::ApplyOpts,
            }
            let a: A = from_args(args)?;
            val(crate::commands::intake_apply(app.clone(), a.root, a.items, a.opts)
                .await
                .map_err(other)?)
        }

        // ---------------------------------------------------------- 只有本机能做
        "open_path" | "dlg_open" | "dlg_current" | "dlg_done" | "settings_open"
        | "settings_hide" | "mini_open" | "mini_hide" | "mini_set_person" | "mini_state"
        | "hotkeys_apply" | "press_combo" | "type_person_name" | "check_path" => {
            Err(bad("这个操作只能在主机上执行"))
        }

        _ => Err(bad(format!("网页端不支持这个操作：{cmd}"))),
    }
}
