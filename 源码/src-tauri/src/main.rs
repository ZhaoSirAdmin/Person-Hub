// 只有一行：调 lib.rs 的 run()
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    zhengjian_guanjia_lib::run()
}
