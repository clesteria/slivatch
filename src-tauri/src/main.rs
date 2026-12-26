// リリースビルド時に余計なコンソールウィンドウを出さない設定
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(exit_code) = slivatch_lib::cli::try_run_cli(&args) {
        std::process::exit(exit_code);
    }
    slivatch_lib::run();
}
