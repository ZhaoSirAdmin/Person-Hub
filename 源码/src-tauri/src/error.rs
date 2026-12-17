use serde::Serialize;

/// 全项目唯一的错误类型。前端拿到的是 { code, message }。
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("文件不存在：{0}")]
    NotFound(String),
    #[error("没有权限：{0}")]
    Denied(String),
    #[error("{0}")]
    BadData(String),
    #[error("磁盘错误：{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Other(String),
}

impl Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let code = match self {
            AppError::NotFound(_) => "NOT_FOUND",
            AppError::Denied(_) => "DENIED",
            AppError::BadData(_) => "BAD_DATA",
            AppError::Io(_) => "IO",
            AppError::Other(_) => "OTHER",
        };
        let mut st = s.serialize_struct("AppError", 2)?;
        st.serialize_field("code", code)?;
        st.serialize_field("message", &self.to_string())?;
        st.end()
    }
}

pub type AppResult<T> = Result<T, AppError>;

/// 命令统一包一层：panic 不许逃出命令边界（铁律 6 / 9.2）
pub async fn guard<T, F>(f: F) -> AppResult<T>
where
    F: FnOnce() -> AppResult<T> + Send + 'static,
    T: Send + 'static,
{
    match tauri::async_runtime::spawn_blocking(move || {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
    })
    .await
    {
        // spawn_blocking 一层、catch_unwind 一层、业务 Result 一层
        Ok(Ok(Ok(v))) => Ok(v),
        Ok(Ok(Err(e))) => Err(e),
        Ok(Err(p)) => {
            let msg = p
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| p.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "未知 panic".into());
            eprintln!("[panic] {msg}");
            // GUI 程序的 stderr 用户看不见：同步落一份到诊断日志，排查时才有据可查
            crate::log::diag(&format!("命令 panic：{msg}"));
            Err(AppError::Other(format!("内部错误：{msg}")))
        }
        Err(e) => Err(AppError::Other(format!("后台任务失败：{e}"))),
    }
}
