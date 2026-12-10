use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cert {
    pub file_name: String,
    pub cert_type: String,
    pub ext: String,
    pub size: u64,
    pub modified: i64,
    pub path: String,
    /// 图片才能预览
    pub previewable: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    pub dir_name: String,
    pub name: String,
    pub id_card: String,
    pub path: String,
    pub certs: Vec<Cert>,
    pub types: Vec<String>,
    pub issues: Vec<String>,
    pub missing: Vec<String>,
    pub updated: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanReport {
    pub root: String,
    pub persons: Vec<Person>,
    pub total_certs: usize,
    pub issue_count: usize,
    pub scanned_at: String,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonChange {
    pub new_dir_name: String,
    pub renamed_files: usize,
    pub failed: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenamePlanItem {
    pub id: String,
    pub kind: String,   // dir | file
    pub dir_rel: String,
    pub from_rel: String,
    pub to_rel: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameReport {
    pub done: usize,
    pub failed: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExcelRow {
    pub row: usize,
    pub name: String,
    pub id_card: String,
    pub error: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub created: Vec<String>,
    pub skipped: Vec<String>,
    pub failed: Vec<String>,
}
