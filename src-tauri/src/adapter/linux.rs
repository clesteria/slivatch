use super::{ClipboardBackend, Notifier};

/// Linux 向けアダプタのプレースホルダ（Phase 4 で X11 / Wayland を実装する）。
/// 共通の変更カウンタを持たない環境では `change_token()` が `None` を返し、監視ループのフォールバックを使用する。
pub struct LinuxClipboardBackend;

impl ClipboardBackend for LinuxClipboardBackend {
    fn change_token(&self) -> Option<i64> {
        None
    }

    fn read_text(&self) -> Option<String> {
        None
    }

    fn write_text(&self, _text: &str) -> Result<(), String> {
        Err("Linux 向けクリップボードバックエンドは Phase 4 で実装予定".to_string())
    }

    fn is_sensitive(&self) -> bool {
        false
    }

    fn active_app_id(&self) -> Option<String> {
        None
    }
}

/// Linux 向け通知アダプタのプレースホルダ（Phase 4 で実装する）。
pub struct LinuxNotifier;

impl Notifier for LinuxNotifier {
    fn notify(&self, _title: &str, _body: &str) {}
}
