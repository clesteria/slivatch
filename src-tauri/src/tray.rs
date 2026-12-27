use crate::commands::{show_main_window, AppState};
use crate::watcher::write_clipboard_suppressed;
use tauri::image::Image;
use tauri::menu::{Menu, MenuBuilder, MenuItem, PredefinedMenuItem};
use tauri::tray::{TrayIcon, TrayIconBuilder};
use tauri::{AppHandle, Manager, Wry};

pub const TRAY_ID: &str = "main-tray";
const MENU_OPEN: &str = "open";
const MENU_RELOAD: &str = "reload";
const MENU_COPY_CONFIG_PATH: &str = "copy_config_path";
const MENU_CLEAR: &str = "clear";
const MENU_QUIT: &str = "quit";
const MENU_ERROR_SUMMARY: &str = "error_summary";

const NORMAL_ICON_BYTES: &[u8] = include_bytes!("../icons/tray.png");
const ALERT_ICON_BYTES: &[u8] = include_bytes!("../icons/tray-alert.png");

/// 現在のアラート状態に応じたトレイメニューを構築する。
pub fn build_tray_menu(app: &AppHandle, error: Option<&str>) -> tauri::Result<Menu<Wry>> {
    let mut builder = MenuBuilder::new(app);

    if let Some(err_msg) = error {
        let summary = format!("⚠ 設定エラー: {}", truncate_error(err_msg, 60));
        // macOS ダークテーマで disabled (灰色) にすると背景に溶け込むため有効状態で表示し、クリックは無視する
        let err_item = MenuItem::with_id(app, MENU_ERROR_SUMMARY, summary, true, None::<&str>)?;
        let sep = PredefinedMenuItem::separator(app)?;
        builder = builder.item(&err_item).item(&sep);
    }

    let open = MenuItem::with_id(app, MENU_OPEN, "履歴を開く", true, None::<&str>)?;
    let reload = MenuItem::with_id(app, MENU_RELOAD, "設定を再読み込み", true, None::<&str>)?;
    let copy_path = MenuItem::with_id(
        app,
        MENU_COPY_CONFIG_PATH,
        "設定ファイルのパスをコピー",
        true,
        None::<&str>,
    )?;
    let clear = MenuItem::with_id(app, MENU_CLEAR, "履歴を全消去", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, MENU_QUIT, "終了", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;

    builder
        .item(&open)
        .item(&reload)
        .item(&copy_path)
        .item(&sep1)
        .item(&clear)
        .item(&sep2)
        .item(&quit)
        .build()
}

/// トレイアイコンとメニューを初期化して登録する。
pub fn setup_tray(app: &AppHandle, initial_error: Option<&str>) -> tauri::Result<TrayIcon<Wry>> {
    let menu = build_tray_menu(app, initial_error)?;
    let icon = load_tray_icon(initial_error.is_some())?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID);
    builder = if initial_error.is_some() {
        builder.icon(icon)
    } else {
        builder.icon_templated(icon)
    };
    builder
        .tooltip(if initial_error.is_some() {
            "クリップボード履歴（設定エラー）"
        } else {
            "クリップボード履歴"
        })
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| {
            handle_menu_event(app, event.id.as_ref());
        })
        .build(app)
}

/// アラート状態に応じてトレイアイコンとメニューを更新する。
pub fn update_tray_state(app: &AppHandle, error: Option<&str>) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    if let Ok(menu) = build_tray_menu(app, error) {
        let _ = tray.set_menu(Some(menu));
    }
    if let Ok(icon) = load_tray_icon(error.is_some()) {
        if error.is_some() {
            let _ = tray.set_icon(Some(icon));
        } else {
            let _ = tray.set_icon_templated(Some(icon));
        }
    }
    let tooltip = if error.is_some() {
        "クリップボード履歴（設定エラー）"
    } else {
        "クリップボード履歴"
    };
    let _ = tray.set_tooltip(Some(tooltip));
}

fn load_tray_icon(alert: bool) -> tauri::Result<Image<'static>> {
    let bytes = if alert {
        ALERT_ICON_BYTES
    } else {
        NORMAL_ICON_BYTES
    };
    Image::from_bytes(bytes)
}

fn handle_menu_event(app: &AppHandle, id: &str) {
    match id {
        MENU_OPEN => show_main_window(app),
        MENU_RELOAD => {
            crate::reload_config_and_apply(app);
        }
        MENU_COPY_CONFIG_PATH => {
            if let Some(state) = app.try_state::<AppState>() {
                let path_str = state.paths.config_file.to_string_lossy().into_owned();
                let _ = write_clipboard_suppressed(
                    state.clipboard.as_ref(),
                    &state.poll_state,
                    &path_str,
                );
            }
        }
        MENU_CLEAR => {
            // トレイの「履歴を全消去」ではピン留め済み項目を残す（spec.md 準拠）
            if let Some(state) = app.try_state::<AppState>() {
                if let Ok(store) = state.store.lock() {
                    let _ = store.clear(false);
                }
            }
            use tauri::Emitter;
            let _ = app.emit("history-cleared", ());
        }
        MENU_QUIT => {
            app.exit(0);
        }
        _ => {}
    }
}

fn truncate_error(msg: &str, max_chars: usize) -> String {
    let single_line = msg.replace('\n', " ");
    if single_line.chars().count() <= max_chars {
        single_line
    } else {
        let truncated: String = single_line.chars().take(max_chars).collect();
        format!("{truncated}…")
    }
}
