pub mod adapter;
pub mod cli;
pub mod commands;
pub mod core;
pub mod tray;
pub mod watcher;

use crate::adapter::{default_clipboard_backend, default_notifier};
use crate::commands::{
    delete_history_entry, get_ui_config, hide_main_window, hide_popup, list_history,
    select_and_copy_entry, show_main_window, toggle_main_window, toggle_pin_entry, AppState,
};
use crate::core::config::{load_or_create_config, Config};
use crate::core::paths::resolve_paths;
use crate::core::store::HistoryStore;
use crate::tray::{setup_tray, update_tray_state};
use crate::watcher::PollState;
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

/// グローバルショートカットを登録し、失敗時は既存設定を維持してエラー文字列を返す。
fn apply_shortcut(app: &AppHandle, previous: Option<&str>, next: &str) -> Result<(), String> {
    let gs = app.global_shortcut();
    if let Some(prev) = previous {
        if prev != next {
            let _ = gs.unregister(prev);
        }
    }
    if previous == Some(next) && gs.is_registered(next) {
        return Ok(());
    }
    match gs.on_shortcut(next, |app_handle, _shortcut, event| {
        if event.state() == ShortcutState::Pressed {
            toggle_main_window(app_handle);
        }
    }) {
        Ok(()) => Ok(()),
        Err(e) => {
            // 再登録失敗時は可能なら既存ショートカットを復旧する
            if let Some(prev) = previous {
                if prev != next {
                    let _ = gs.on_shortcut(prev, |app_handle, _shortcut, event| {
                        if event.state() == ShortcutState::Pressed {
                            toggle_main_window(app_handle);
                        }
                    });
                }
            }
            Err(format!("ショートカット ({next}) の登録に失敗: {e}"))
        }
    }
}

/// 設定エラー通知を送信すべきか判定し、直近の通知状態を更新する純粋関数。
/// - 異常検知時の初回（またはエラー内容変化時）のみ `true` を返す。
/// - 同一エラーが継続している間は `false` を返す。
/// - 正常復帰（`None`）時は状態をクリアして `false` を返す。
fn should_notify_config_error(last_notified: &mut Option<String>, next_error: Option<&str>) -> bool {
    match next_error {
        Some(msg) => {
            if last_notified.as_deref() != Some(msg) {
                *last_notified = Some(msg.to_string());
                true
            } else {
                false
            }
        }
        None => {
            *last_notified = None;
            false
        }
    }
}

/// エラー状態の遷移を反映し、トレイ表示と OS 通知（初回検知時 1 回のみ）を更新する。
fn sync_config_error_state(app: &AppHandle, state: &AppState, next_error: Option<String>) {
    if let Ok(mut err_slot) = state.config_error.lock() {
        *err_slot = next_error.clone();
    }
    update_tray_state(app, next_error.as_deref());

    let should_notify = {
        let mut last = state
            .last_notified_error
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        should_notify_config_error(&mut last, next_error.as_deref())
    };

    if should_notify {
        if let Some(msg) = next_error {
            state.notifier.notify("クリップボード履歴: 設定エラー", &msg);
        }
    }
}

/// `config.toml` を再読み込みし、設定・ショートカット・トレイ状態・UI へ反映する。
pub fn reload_config_and_apply(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };

    let current_cfg = state
        .config
        .lock()
        .map(|c| c.clone())
        .unwrap_or_else(|_| Config::default());

    let result = load_or_create_config(&state.paths.config_file, Some(&current_cfg));
    if let Some(err) = result.error {
        sync_config_error_state(app, &state, Some(err));
        return;
    }

    let next_cfg = result.config;
    if let Err(shortcut_err) =
        apply_shortcut(app, Some(&current_cfg.shortcut), &next_cfg.shortcut)
    {
        // ショートカットのみ失敗した場合は直前の有効ショートカットを維持しつつ他項目を反映する
        let mut merged = next_cfg.clone();
        merged.shortcut = current_cfg.shortcut;
        if let Ok(mut slot) = state.config.lock() {
            *slot = merged;
        }
        let _ = app.emit("config-updated", ());
        sync_config_error_state(app, &state, Some(shortcut_err));
        return;
    }

    if let Ok(mut slot) = state.config.lock() {
        *slot = next_cfg;
    }
    sync_config_error_state(app, &state, None);
    let _ = app.emit("config-updated", ());
}

/// `config.toml` の変更をデバウンス付きで監視するスレッドを起動する。
fn spawn_config_watcher(app: AppHandle, paths: crate::core::paths::AppPaths) {
    let (tx, rx) = mpsc::channel();
    let config_file = paths.config_file.clone();
    let config_dir = paths.config_dir.clone();

    thread::spawn(move || {
        let mut watcher: RecommendedWatcher = match Watcher::new(
            move |res: notify::Result<notify::Event>| {
                if let Ok(event) = res {
                    let target_name = config_file.file_name();
                    let is_relevant = matches!(
                        event.kind,
                        EventKind::Modify(_) | EventKind::Create(_) | EventKind::Remove(_)
                    ) && event.paths.iter().any(|p| {
                        p == &config_file || (target_name.is_some() && p.file_name() == target_name)
                    });
                    if is_relevant {
                        let _ = tx.send(Instant::now());
                    }
                }
            },
            notify::Config::default(),
        ) {
            Ok(w) => w,
            Err(e) => {
                eprintln!("config.toml 監視の初期化に失敗: {e}");
                return;
            }
        };

        if let Err(e) = watcher.watch(&config_dir, RecursiveMode::NonRecursive) {
            eprintln!("設定ディレクトリの監視開始に失敗: {e}");
            return;
        }

        let debounce = Duration::from_millis(250);
        loop {
            if rx.recv().is_err() {
                break;
            }
            // 短時間の連続イベント（エディタの原子保存等）を 1 回にまとめる
            while rx.recv_timeout(debounce).is_ok() {}
            reload_config_and_apply(&app);
        }
    });
}

/// バックグラウンドのクリップボード監視スレッドを起動する。
fn spawn_clipboard_watcher(state: &AppState) {
    let config = Arc::clone(&state.config);
    let store = Arc::clone(&state.store);
    let clipboard = Arc::clone(&state.clipboard);
    let poll_state = Arc::clone(&state.poll_state);

    thread::spawn(move || {
        if let Ok(mut ps) = poll_state.lock() {
            ps.initialize(clipboard.as_ref());
        }
        loop {
            let (interval_ms, excluded_apps) = match config.lock() {
                Ok(c) => (c.poll_interval_ms.max(50), c.excluded_apps.clone()),
                Err(_) => (300, Vec::new()),
            };
            thread::sleep(Duration::from_millis(interval_ms));

            if let (Ok(mut ps), Ok(st)) = (poll_state.lock(), store.lock()) {
                if let Err(e) = ps.poll_once(clipboard.as_ref(), &st, &excluded_apps) {
                    eprintln!("クリップボード監視エラー: {e}");
                }
            }
        }
    });
}

/// アプリケーションのエントリポイント。
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let paths = resolve_paths().expect("XDG パスの解決に失敗した");
    let initial_load = load_or_create_config(&paths.config_file, None);
    let initial_error = initial_load.error.clone();
    let store = HistoryStore::open(&paths.db_file).expect("SQLite データベースの初期化に失敗した");
    let clipboard: Arc<dyn crate::adapter::ClipboardBackend> =
        Arc::from(default_clipboard_backend());
    let notifier: Arc<dyn crate::adapter::Notifier> = Arc::from(default_notifier());

    let app_state = AppState {
        paths: paths.clone(),
        config: Arc::new(Mutex::new(initial_load.config)),
        config_error: Arc::new(Mutex::new(initial_error.clone())),
        last_notified_error: Arc::new(Mutex::new(None)),
        store: Arc::new(Mutex::new(store)),
        clipboard,
        poll_state: Arc::new(Mutex::new(PollState::default())),
        notifier,
    };

    let builder = tauri::Builder::default();
    let builder = crate::adapter::init_overlay_plugin(builder);

    builder
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app);
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(app_state)
        .invoke_handler(tauri::generate_handler![
            list_history,
            select_and_copy_entry,
            toggle_pin_entry,
            delete_history_entry,
            get_ui_config,
            hide_popup,
        ])
        .on_window_event(|window, event| {
            if let WindowEvent::Focused(false) = event {
                hide_main_window(window.app_handle());
            }
        })
        .setup(move |app| {
            // macOS では Dock アイコンを表示せずトレイ常駐のみにする
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let handle = app.handle().clone();
            if let Some(main_window) = handle.get_webview_window("main") {
                crate::adapter::configure_fullscreen_overlay(&main_window);
            }
            let state = handle.state::<AppState>();
            let initial_shortcut = state.config.lock().map(|c| c.shortcut.clone()).ok();

            let mut startup_error = initial_error.clone();
            if let Some(shortcut) = initial_shortcut {
                if let Err(err) = apply_shortcut(&handle, None, &shortcut) {
                    if startup_error.is_none() {
                        startup_error = Some(err);
                    }
                }
            }

            let _tray = setup_tray(&handle, startup_error.as_deref())?;
            sync_config_error_state(&handle, &state, startup_error);

            spawn_clipboard_watcher(&state);
            spawn_config_watcher(handle, paths.clone());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("Tauri アプリケーションの起動に失敗した");
}

#[cfg(test)]
mod tests {
    use super::should_notify_config_error;

    #[test]
    fn notifies_once_per_error_and_resets_after_recovery() {
        let mut last = None;

        // 初回エラー検知は通知する
        assert!(should_notify_config_error(&mut last, Some("poll_interval_ms = 0")));
        // 同一エラー継続中は通知しない
        assert!(!should_notify_config_error(&mut last, Some("poll_interval_ms = 0")));
        // 別エラーへ変化した場合は通知する
        assert!(should_notify_config_error(&mut last, Some("shortcut invalid")));
        // 正常復帰時は通知せず状態をリセットする
        assert!(!should_notify_config_error(&mut last, None));
        // 復帰後に同じエラーが再発した場合は再度通知する
        assert!(should_notify_config_error(&mut last, Some("shortcut invalid")));
    }
}
