#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "linux")]
mod linux;

/// OS ごとのクリップボード読み書き・変更検知・機密判定・コピー元アプリ取得の抽象境界。
/// 上位層に `#[cfg(target_os = ...)]` を散らさないため、プラットフォーム差分をここに閉じ込める。
pub trait ClipboardBackend: Send + Sync {
    /// OS 固有の変更カウンタ（macOS: `NSPasteboard.changeCount` 等）を返す。
    /// 共通カウンタを持たない Linux 環境では `None` を返し、監視ループ側の内容比較フォールバックへ切り替える。
    fn change_token(&self) -> Option<i64>;

    /// 現在のクリップボードのプレーンテキストを取得する。テキスト以外または空なら `None`。
    fn read_text(&self) -> Option<String>;

    /// 指定テキストを現在のクリップボードへ書き込む。
    fn write_text(&self, text: &str) -> Result<(), String>;

    /// OS の機密情報フラグが付与されているかを判定する。
    /// 未対応環境では `false` を返す。
    fn is_sensitive(&self) -> bool;

    /// コピー元（現在前面）のアプリ識別子を返す。
    /// - macOS: Bundle ID
    /// - Linux (X11): `WM_CLASS`
    /// - Linux (Wayland): コンポジタ制約で取得不可な場合は `None`（ベストエフォート）
    fn active_app_id(&self) -> Option<String>;
}

/// OS デスクトップ通知の抽象境界。
pub trait Notifier: Send + Sync {
    /// タイトルと本文を通知する。通知失敗時もアプリ本体は継続する。
    fn notify(&self, title: &str, body: &str);
}

/// 現在の OS 向け既定のクリップボードバックエンドを生成する。
pub fn default_clipboard_backend() -> Box<dyn ClipboardBackend> {
    #[cfg(target_os = "macos")]
    {
        Box::new(macos::MacosClipboardBackend)
    }
    #[cfg(target_os = "linux")]
    {
        Box::new(linux::LinuxClipboardBackend)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        Box::new(UnsupportedClipboardBackend)
    }
}

/// 現在の OS 向け既定の通知アダプタを生成する。
pub fn default_notifier() -> Box<dyn Notifier> {
    #[cfg(target_os = "macos")]
    {
        Box::new(macos::MacosNotifier)
    }
    #[cfg(target_os = "linux")]
    {
        Box::new(linux::LinuxNotifier)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        Box::new(NoopNotifier)
    }
}

/// オーバーレイ表示に必要な OS 固有プラグインを登録する。
pub fn init_overlay_plugin(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    #[cfg(target_os = "macos")]
    {
        macos::init_overlay_plugin(builder)
    }
    #[cfg(not(target_os = "macos"))]
    {
        builder
    }
}

/// 全画面アプリの上でもポップアップを表示できるよう OS 固有ウィンドウ属性を設定する。
/// `window` には Tauri の `WebviewWindow` を渡す（`#[cfg(target_os = ...)]` をアダプタ層に閉じるため）。
pub fn configure_fullscreen_overlay(window: &tauri::WebviewWindow) {
    #[cfg(target_os = "macos")]
    {
        macos::configure_fullscreen_overlay_window(window);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window.set_visible_on_all_workspaces(true);
        let _ = window.set_always_on_top(true);
    }
}

/// 全画面アプリ上の現在 Space を切り替えずにポップアップを前面表示してフォーカスを当てる。
pub fn show_fullscreen_overlay(app: &tauri::AppHandle, window: &tauri::WebviewWindow) {
    #[cfg(target_os = "macos")]
    {
        macos::show_fullscreen_overlay_window(app, window);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// オーバーレイウィンドウを非表示にする。
pub fn hide_fullscreen_overlay(app: &tauri::AppHandle, window: &tauri::WebviewWindow) {
    #[cfg(target_os = "macos")]
    {
        macos::hide_fullscreen_overlay_window(app, window);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        let _ = window.hide();
    }
}

/// オーバーレイウィンドウが表示中かどうかを返す。
pub fn is_fullscreen_overlay_visible(app: &tauri::AppHandle, window: &tauri::WebviewWindow) -> bool {
    #[cfg(target_os = "macos")]
    {
        macos::is_fullscreen_overlay_visible(app, window)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        window.is_visible().unwrap_or(false)
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
struct UnsupportedClipboardBackend;

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
impl ClipboardBackend for UnsupportedClipboardBackend {
    fn change_token(&self) -> Option<i64> {
        None
    }

    fn read_text(&self) -> Option<String> {
        None
    }

    fn write_text(&self, _text: &str) -> Result<(), String> {
        Err("この OS はクリップボードバックエンド未対応".to_string())
    }

    fn is_sensitive(&self) -> bool {
        false
    }

    fn active_app_id(&self) -> Option<String> {
        None
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
struct NoopNotifier;

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
impl Notifier for NoopNotifier {
    fn notify(&self, _title: &str, _body: &str) {}
}
