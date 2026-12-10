use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

fn collect(dir: &Path, base: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, base, out);
        } else if let Ok(rel) = path.strip_prefix(base) {
            out.push((rel.to_string_lossy().replace('\\', "/"), path));
        }
    }
}

/// 把 `../dist` 编进二进制：局域网共享时网页直接从内存发，不用带一堆静态文件。
/// 先跑 `pnpm build` 才有 dist；没有就生成空表，共享页会 404（不影响桌面端）。
fn embed_web_assets() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let dist = manifest.join("../dist");
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let mut assets = Vec::new();
    if dist.is_dir() {
        collect(&dist, &dist, &mut assets);
        assets.sort_by(|a, b| a.0.cmp(&b.0));
    }
    let mut code = String::from("pub static WEB_ASSETS: &[(&str, &[u8])] = &[\n");
    for (rel, path) in &assets {
        let abs = path.to_string_lossy().replace('\\', "/");
        let _ = writeln!(
            code,
            "    ({:?}, include_bytes!({:?}) as &[u8]),",
            rel, abs
        );
        println!("cargo:rerun-if-changed={}", path.display());
    }
    code.push_str("];\n");
    let _ = fs::write(out_dir.join("web_assets.rs"), code);
    println!("cargo:rerun-if-changed={}", dist.display());
}

fn main() {
    embed_web_assets();
    tauri_build::build()
}
