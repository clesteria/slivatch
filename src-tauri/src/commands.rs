use crate::adapter::{ClipboardBackend, Notifier};
use crate::core::config::Config;
use crate::core::paths::AppPaths;
use crate::core::store::{HistoryEntry, HistoryStore, DEFAULT_LIST_LIMIT, MAX_LIST_LIMIT};
use crate::watcher::{write_clipboard_suppressed, PollState};
use serde::Serialize;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager, State};

const MAX_QUERY_BYTES: usize = 4096;

/// アプリ全体で共有するバックエンド状態。
pub struct AppState {
    pub paths: AppPaths,
    pub config: Arc<Mutex<Config>>,
    pub config_error: Arc<Mutex<Option<String>>>,
    pub last_notified_error: Arc<Mutex<Option<String>>>,
    pub store: Arc<Mutex<HistoryStore>>,
    pub clipboard: Arc<dyn ClipboardBackend>,
    pub poll_state: Arc<Mutex<PollState>>,
    pub notifier: Arc<dyn Notifier>,
}

/// フロントエンドへ返す最小 UI 設定。
#[derive(Debug, Clone, Serialize)]
pub struct UiConfig {
    pub font_family: String,
    pub font_size_px: u32,
}

fn validate_entry_id(id: i64) -> Result<i64, String> {
    if id <= 0 {
        return Err("無効な履歴 ID".to_string());
    }
    Ok(id)
}

#[tauri::command]
pub fn list_history(
    state: State<'_, AppState>,
    query: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<HistoryEntry>, String> {
    if let Some(ref q) = query {
        if q.len() > MAX_QUERY_BYTES {
            return Err("検索クエリが長すぎる".to_string());
        }
    }
    let effective_limit = limit.unwrap_or(DEFAULT_LIST_LIMIT).clamp(1, MAX_LIST_LIMIT);
    let store = state
        .store
        .lock()
        .map_err(|_| "履歴ストアのロック取得に失敗".to_string())?;
    store.list(query.as_deref(), effective_limit)
}

#[tauri::command]
pub fn select_and_copy_entry(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> Result<(), String> {
    let valid_id = validate_entry_id(id)?;
    let content = {
        let store = state
            .store
            .lock()
            .map_err(|_| "履歴ストアのロック取得に失敗".to_string())?;
        store
            .get_content_by_id(valid_id)?
            .ok_or_else(|| "指定された履歴が見つからない".to_string())?
    };

    write_clipboard_suppressed(state.clipboard.as_ref(), &state.poll_state, &content)?;
    hide_main_window(&app);
    Ok(())
}

#[tauri::command]
pub fn toggle_pin_entry(state: State<'_, AppState>, id: i64) -> Result<bool, String> {
    let valid_id = validate_entry_id(id)?;
    let store = state
        .store
        .lock()
        .map_err(|_| "履歴ストアのロック取得に失敗".to_string())?;
    store
        .toggle_pin(valid_id)?
        .ok_or_else(|| "指定された履歴が見つからない".to_string())
}

#[tauri::command]
pub fn delete_history_entry(state: State<'_, AppState>, id: i64) -> Result<bool, String> {
    let valid_id = validate_entry_id(id)?;
    let store = state
        .store
        .lock()
        .map_err(|_| "履歴ストアのロック取得に失敗".to_string())?;
    store.delete(valid_id)
}

#[tauri::command]
pub fn get_ui_config(state: State<'_, AppState>) -> Result<UiConfig, String> {
    let cfg = state
        .config
        .lock()
        .map_err(|_| "設定状態のロック取得に失敗".to_string())?;
    Ok(UiConfig {
        font_family: cfg.font_family.clone(),
        font_size_px: cfg.font_size_px,
    })
}

#[tauri::command]
pub fn hide_popup(app: AppHandle) -> Result<(), String> {
    hide_main_window(&app);
    Ok(())
}

/// ポップアップウィンドウを表示し、サイズ設定を適用してフロントへリフレッシュ通知を送る。
/// グローバルショートカット・トレイメニュー・将来の Wayland IPC から共通利用する。
pub fn show_main_window(app: &AppHandle) {
    let app_for_main = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(state) = app_for_main.try_state::<AppState>() {
            if let Ok(cfg) = state.config.lock() {
                if let Some(window) = app_for_main.get_webview_window("main") {
                    let _ = window.set_size(tauri::LogicalSize::new(
                        cfg.window_width as f64,
                        cfg.window_height as f64,
                    ));
                    let _ = window.center();
                    crate::adapter::show_fullscreen_overlay(&app_for_main, &window);
                }
            }
        }
        use tauri::Emitter;
        let _ = app_for_main.emit("popup-opened", ());
    });
}

/// ポップアップウィンドウを非表示にする。
pub fn hide_main_window(app: &AppHandle) {
    let app_for_main = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(window) = app_for_main.get_webview_window("main") {
            crate::adapter::hide_fullscreen_overlay(&app_for_main, &window);
        }
    });
}

/// ポップアップウィンドウの表示/非表示を切り替える。
pub fn toggle_main_window(app: &AppHandle) {
    let is_visible = app
        .get_webview_window("main")
        .map(|w| crate::adapter::is_fullscreen_overlay_visible(app, &w))
        .unwrap_or(false);
    if is_visible {
        hide_main_window(app);
    } else {
        show_main_window(app);
    }
}
