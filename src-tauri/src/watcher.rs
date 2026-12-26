use crate::adapter::ClipboardBackend;
use crate::core::filter::{evaluate_candidate, ClipboardCandidate, SkipReason};
use crate::core::store::HistoryStore;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

/// 自己書き込み抑止のため、直前にアプリ自身が書き込んだ状態を記録する。
#[derive(Debug, Default)]
struct SelfWriteGuard {
    suppressed_token: Option<i64>,
    suppressed_content: Option<String>,
}

/// クリップボード監視の状態機械。
/// OS 固有実装から分離しており、フェイクバックエンドで単体テストできる。
#[derive(Debug, Default)]
pub struct PollState {
    last_token: Option<i64>,
    last_seen_text: Option<String>,
    initialized: bool,
    self_write: SelfWriteGuard,
}

impl PollState {
    /// アプリ起動直後の現在状態をベースラインとして記録する。
    pub fn initialize(&mut self, backend: &dyn ClipboardBackend) {
        self.last_token = backend.change_token();
        if self.last_token.is_none() {
            self.last_seen_text = backend.read_text();
        }
        self.initialized = true;
    }

    /// アプリ自身によるクリップボード書き込みを記録し、直後の監視ティックで二重保存を抑止する。
    pub fn mark_self_write(&mut self, backend: &dyn ClipboardBackend, content: &str) {
        self.self_write.suppressed_token = backend.change_token();
        self.self_write.suppressed_content = Some(content.to_string());
    }

    /// 1 ティック分の変更検知・フィルタ・保存処理を実行する。
    /// 新規保存した場合 `Ok(true)`、変更なしまたは抑止した場合 `Ok(false)` を返す。
    pub fn poll_once(
        &mut self,
        backend: &dyn ClipboardBackend,
        store: &HistoryStore,
        excluded_apps: &[String],
    ) -> Result<bool, String> {
        if !self.initialized {
            self.initialize(backend);
            return Ok(false);
        }

        let current_token = backend.change_token();
        let text = if let Some(token) = current_token {
            // 変更カウンタが変化していない場合は全文読み出しを行わず早期リターンする
            if self.last_token == Some(token) {
                return Ok(false);
            }
            self.last_token = Some(token);
            let Some(t) = backend.read_text() else {
                return Ok(false);
            };
            t
        } else {
            // カウンタ非対応 OS（一部 Linux 環境）向けフォールバック
            let Some(t) = backend.read_text() else {
                self.last_seen_text = None;
                return Ok(false);
            };
            if self.last_seen_text.as_deref() == Some(t.as_str()) {
                return Ok(false);
            }
            self.last_seen_text = Some(t.clone());
            t
        };

        let is_self_write = self.consume_self_write_match(current_token, &text);
        let is_sensitive = if is_self_write {
            false
        } else {
            backend.is_sensitive()
        };
        let source_app = if is_self_write || is_sensitive {
            None
        } else {
            backend.active_app_id()
        };

        let candidate = ClipboardCandidate {
            content: &text,
            is_sensitive,
            source_app: source_app.as_deref(),
            is_self_write,
        };
        let last_content = store.latest_content()?;

        match evaluate_candidate(&candidate, last_content.as_deref(), excluded_apps) {
            Ok(()) => {
                let inserted = store.insert_if_new(&text, now_unix_ms())?;
                Ok(inserted.is_some())
            }
            Err(reason) => {
                // 機密情報保護のため、クリップボード本文はログへ出力しない
                if matches!(reason, SkipReason::TooLarge) {
                    eprintln!("クリップボード項目をスキップした（理由: 1MB上限超過）");
                }
                Ok(false)
            }
        }
    }

    fn consume_self_write_match(&mut self, current_token: Option<i64>, text: &str) -> bool {
        let token_matched = self.self_write.suppressed_token.is_some()
            && self.self_write.suppressed_token == current_token;
        let content_matched = self.self_write.suppressed_content.as_deref() == Some(text);

        if token_matched || content_matched {
            self.self_write = SelfWriteGuard::default();
            true
        } else if self.self_write.suppressed_content.is_some() {
            // 別の外部コピーが先に来た場合は古い自己書き込みガードを破棄する
            self.self_write = SelfWriteGuard::default();
            false
        } else {
            false
        }
    }
}

/// 自己書き込み抑止付きでクリップボードへテキストを書き込む共通ヘルパー。
pub fn write_clipboard_suppressed(
    backend: &dyn ClipboardBackend,
    poll_state: &Arc<Mutex<PollState>>,
    text: &str,
) -> Result<(), String> {
    backend.write_text(text)?;
    if let Ok(mut state) = poll_state.lock() {
        state.mark_self_write(backend, text);
    }
    Ok(())
}

fn now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct FakeClipboard {
        token: Mutex<Option<i64>>,
        text: Mutex<Option<String>>,
        sensitive: Mutex<bool>,
        app_id: Mutex<Option<String>>,
        read_calls: AtomicUsize,
    }

    impl FakeClipboard {
        fn with_token(token: Option<i64>, text: Option<&str>) -> Self {
            Self {
                token: Mutex::new(token),
                text: Mutex::new(text.map(str::to_string)),
                sensitive: Mutex::new(false),
                app_id: Mutex::new(None),
                read_calls: AtomicUsize::new(0),
            }
        }

        fn set_copy(&self, token: Option<i64>, text: &str) {
            *self.token.lock().unwrap() = token;
            *self.text.lock().unwrap() = Some(text.to_string());
        }
    }

    impl ClipboardBackend for FakeClipboard {
        fn change_token(&self) -> Option<i64> {
            *self.token.lock().unwrap()
        }

        fn read_text(&self) -> Option<String> {
            self.read_calls.fetch_add(1, Ordering::SeqCst);
            self.text.lock().unwrap().clone()
        }

        fn write_text(&self, text: &str) -> Result<(), String> {
            let mut token = self.token.lock().unwrap();
            if let Some(t) = *token {
                *token = Some(t + 1);
            }
            *self.text.lock().unwrap() = Some(text.to_string());
            Ok(())
        }

        fn is_sensitive(&self) -> bool {
            *self.sensitive.lock().unwrap()
        }

        fn active_app_id(&self) -> Option<String> {
            self.app_id.lock().unwrap().clone()
        }
    }

    #[test]
    fn skips_read_text_when_change_token_unchanged() {
        let backend = FakeClipboard::with_token(Some(1), Some("initial"));
        let store = HistoryStore::open_in_memory().expect("open");
        let mut state = PollState::default();

        assert!(!state.poll_once(&backend, &store, &[]).expect("init"));
        assert_eq!(backend.read_calls.load(Ordering::SeqCst), 0);

        assert!(!state.poll_once(&backend, &store, &[]).expect("unchanged"));
        assert_eq!(backend.read_calls.load(Ordering::SeqCst), 0);

        backend.set_copy(Some(2), "new-item");
        assert!(state.poll_once(&backend, &store, &[]).expect("changed"));
        assert_eq!(backend.read_calls.load(Ordering::SeqCst), 1);

        let items = store.list(None, 100).expect("list");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].content, "new-item");
    }

    #[test]
    fn falls_back_to_content_comparison_when_token_unavailable() {
        let backend = FakeClipboard::with_token(None, Some("initial"));
        let store = HistoryStore::open_in_memory().expect("open");
        let mut state = PollState::default();

        assert!(!state.poll_once(&backend, &store, &[]).expect("init"));
        assert!(!state.poll_once(&backend, &store, &[]).expect("same"));

        backend.set_copy(None, "changed-linux");
        assert!(state.poll_once(&backend, &store, &[]).expect("changed"));

        let items = store.list(None, 100).expect("list");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].content, "changed-linux");
    }

    #[test]
    fn suppresses_self_write_and_sensitive_entries() {
        let backend = FakeClipboard::with_token(Some(10), Some("init"));
        let store = HistoryStore::open_in_memory().expect("open");
        let poll_state = Arc::new(Mutex::new(PollState::default()));

        poll_state.lock().unwrap().initialize(&backend);
        write_clipboard_suppressed(&backend, &poll_state, "/tmp/config.toml").expect("write");

        assert!(!poll_state
            .lock()
            .unwrap()
            .poll_once(&backend, &store, &[])
            .expect("self write skipped"));
        assert!(store.list(None, 100).expect("list").is_empty());

        *backend.sensitive.lock().unwrap() = true;
        backend.set_copy(Some(12), "secret");
        assert!(!poll_state
            .lock()
            .unwrap()
            .poll_once(&backend, &store, &[])
            .expect("sensitive skipped"));
        assert!(store.list(None, 100).expect("list").is_empty());
    }

    #[test]
    fn ignores_excluded_apps() {
        let backend = FakeClipboard::with_token(Some(1), Some("init"));
        let store = HistoryStore::open_in_memory().expect("open");
        let mut state = PollState::default();
        state.initialize(&backend);

        *backend.app_id.lock().unwrap() = Some("com.1password.1password".to_string());
        backend.set_copy(Some(2), "from-1pw");
        let excluded = vec!["com.1password.1password".to_string()];
        assert!(!state.poll_once(&backend, &store, &excluded).expect("excluded"));
        assert!(store.list(None, 100).expect("list").is_empty());
    }

    #[test]
    fn skips_entries_exceeding_1mb_utf8_limit() {
        let backend = FakeClipboard::with_token(Some(1), Some("init"));
        let store = HistoryStore::open_in_memory().expect("open");
        let mut state = PollState::default();
        state.initialize(&backend);

        // マルチバイト文字（3 バイト × 349,526 = 1,048,578 バイト > 1MB）
        let oversized_utf8 = "あ".repeat(349_526);
        assert!(oversized_utf8.len() > crate::core::filter::MAX_ENTRY_BYTES);
        backend.set_copy(Some(2), &oversized_utf8);
        assert!(!state.poll_once(&backend, &store, &[]).expect("oversized"));
        assert!(store.list(None, 100).expect("list").is_empty());

        // 上限ちょうど（1,048,576 バイト）は保存される
        let exact = "a".repeat(crate::core::filter::MAX_ENTRY_BYTES);
        backend.set_copy(Some(3), &exact);
        assert!(state.poll_once(&backend, &store, &[]).expect("exact"));
        assert_eq!(store.list(None, 100).expect("list").len(), 1);
    }
}
