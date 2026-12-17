//! 开机自动启动。
//!
//! 只写当前用户的 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`，不碰系统级、
//! 不需要管理员权限，卸载/取消勾选就把值删掉 —— 便携版换文件夹也不会留垃圾。
//!
//! 值名固定用「证件管家」，数据是 exe 全路径（带引号，防路径里有空格）。
//! 判断「是否已开启」时比对实际路径：程序被挪过目录时，设置里还开着就应该
//! 把注册表里的旧路径纠正过来，而不是继续指向一个不存在的 exe。

use crate::error::{AppError, AppResult};
use std::path::PathBuf;
use windows::core::HSTRING;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, REG_VALUE_TYPE,
};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "证件管家";

fn exe_path() -> Option<PathBuf> {
    std::env::current_exe().ok()
}

fn open(write: bool) -> Option<HKEY> {
    let mut h = HKEY::default();
    let access = if write {
        KEY_QUERY_VALUE | KEY_SET_VALUE
    } else {
        KEY_QUERY_VALUE
    };
    let rc = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            &HSTRING::from(RUN_KEY),
            Some(0),
            access,
            &mut h,
        )
    };
    (rc == ERROR_SUCCESS).then_some(h)
}

/// 读注册表里现在写的启动命令行（没有就 None）
pub fn current_value() -> Option<String> {
    let h = open(false)?;
    let name = HSTRING::from(VALUE_NAME);
    let mut ty = REG_VALUE_TYPE::default();
    let mut len: u32 = 0;
    let rc = unsafe {
        RegQueryValueExW(
            h,
            &name,
            None,
            Some(&mut ty),
            None,
            Some(&mut len),
        )
    };
    if rc != ERROR_SUCCESS || len == 0 {
        unsafe {
            let _ = RegCloseKey(h);
        }
        return None;
    }
    let mut buf = vec![0u8; len as usize];
    let rc = unsafe {
        RegQueryValueExW(
            h,
            &name,
            None,
            Some(&mut ty),
            Some(buf.as_mut_ptr()),
            Some(&mut len),
        )
    };
    unsafe {
        let _ = RegCloseKey(h);
    }
    if rc != ERROR_SUCCESS {
        return None;
    }
    buf.truncate(len as usize);
    // REG_SZ 是 UTF-16，尾部可能带 0
    let wide: Vec<u16> = buf
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|c| *c != 0)
        .collect();
    Some(String::from_utf16_lossy(&wide))
}

/// 注册表现在指向的就是本机的这个 exe 吗
pub fn is_on() -> bool {
    let Some(exe) = exe_path() else {
        return false;
    };
    let Some(v) = current_value() else {
        return false;
    };
    let got = v.trim().trim_matches('"');
    got.eq_ignore_ascii_case(&exe.to_string_lossy())
}

pub fn enable() -> AppResult<()> {
    let exe = exe_path().ok_or_else(|| AppError::Other("取不到 exe 路径".into()))?;
    let h = open(true).ok_or_else(|| AppError::Other("打不开启动项注册表".into()))?;
    let data = format!("\"{}\"", exe.to_string_lossy());
    let name = HSTRING::from(VALUE_NAME);
    // 连同结尾的 0 一起写进去
    let mut bytes: Vec<u8> = data
        .encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(|c| c.to_le_bytes())
        .collect();
    let rc = unsafe {
        RegSetValueExW(
            h,
            &name,
            None,
            REG_SZ,
            Some(bytes.as_mut_slice()),
        )
    };
    unsafe {
        let _ = RegCloseKey(h);
    }
    if rc != ERROR_SUCCESS {
        return Err(AppError::Other(format!("写启动项失败（错误码 {rc:?}）")));
    }
    Ok(())
}

pub fn disable() -> AppResult<()> {
    let Some(h) = open(true) else {
        return Ok(());
    }; // 键都打不开 = 本来就没开
    let name = HSTRING::from(VALUE_NAME);
    let rc = unsafe { RegDeleteValueW(h, &name) };
    unsafe {
        let _ = RegCloseKey(h);
    }
    // 值本来就不存在也算成功
    if rc == ERROR_SUCCESS || current_value().is_none() {
        Ok(())
    } else {
        Err(AppError::Other(format!("删启动项失败（错误码 {rc:?}）")))
    }
}

/// 按设置同步注册表：要开就保证写的是当前 exe 路径，要关就删掉。
/// 每次保存设置和启动时各跑一遍，成本就是一次注册表读，可以忽略。
pub fn sync(app: &tauri::AppHandle) {
    let want = crate::settings::load(app).map(|s| s.auto_start).unwrap_or(false);
    let now = is_on();
    if want == now {
        return;
    }
    match if want { enable() } else { disable() } {
        Ok(()) => crate::log::line(
            app,
            "INFO",
            if want { "已开启开机启动" } else { "已关闭开机启动" },
        ),
        Err(e) => crate::log::line(app, "WARN", &format!("开机启动设置失败：{e}")),
    }
}
