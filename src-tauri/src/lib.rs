/// アプリケーションのエントリポイント。
/// Phase 1 以降の実装でトレイ常駐・監視・IPC コマンドを組み込む。
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("Tauri アプリケーションの起動に失敗した");
}
