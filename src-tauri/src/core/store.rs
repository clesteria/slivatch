use crate::core::filter::MAX_ENTRY_BYTES;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

pub const DEFAULT_LIST_LIMIT: usize = 100;
pub const MAX_LIST_LIMIT: usize = 500;

/// SQLite に保存されるクリップボード履歴 1 件。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: i64,
    pub content: String,
    pub is_pinned: bool,
    /// Unix タイムスタンプ（ミリ秒）。
    pub created_at: i64,
}

/// SQLite `LIKE` 句のワイルドカード文字（`\` / `%` / `_`）をリテラルとして扱うためのエスケープ。
pub fn escape_like_pattern(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\\' | '%' | '_' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

/// 履歴の SQLite 永続化ストア。
pub struct HistoryStore {
    conn: Connection,
}

impl HistoryStore {
    /// 指定パスの SQLite DB を開き、必要なディレクトリ・スキーマを初期化する。
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("データディレクトリの作成に失敗: {e}"))?;
        }
        let conn = Connection::open(path)
            .map_err(|e| format!("SQLite データベースのオープンに失敗: {e}"))?;
        let store = Self { conn };
        store.init_schema()?;
        Ok(store)
    }

    /// テスト用のインメモリ DB を開く。
    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory()
            .map_err(|e| format!("インメモリ SQLite のオープンに失敗: {e}"))?;
        let store = Self { conn };
        store.init_schema()?;
        Ok(store)
    }

    /// `spec.md` 準拠のテーブル・インデックスを作成する。
    pub fn init_schema(&self) -> Result<(), String> {
        self.conn
            .execute_batch(
                r#"
                CREATE TABLE IF NOT EXISTS history (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    content TEXT NOT NULL,
                    is_pinned INTEGER NOT NULL DEFAULT 0,
                    created_at INTEGER NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_history_order
                    ON history(is_pinned DESC, created_at DESC, id DESC);
                "#,
            )
            .map_err(|e| format!("SQLite スキーマ初期化に失敗: {e}"))
    }

    /// 時系列上で直前に追加された履歴の内容を取得する（連続重複抑止用）。
    /// ピン留めの有無に関係なく `created_at DESC, id DESC` で最新 1 件を見る。
    pub fn latest_content(&self) -> Result<Option<String>, String> {
        self.conn
            .query_row(
                "SELECT content FROM history ORDER BY created_at DESC, id DESC LIMIT 1",
                [],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(|e| format!("最新履歴の取得に失敗: {e}"))
    }

    /// 空白・1MB上限・連続重複を検証したうえで履歴を挿入する。
    /// 抑止された場合は `Ok(None)` を返す。
    pub fn insert_if_new(
        &self,
        content: &str,
        created_at_ms: i64,
    ) -> Result<Option<HistoryEntry>, String> {
        if content.trim().is_empty() || content.len() > MAX_ENTRY_BYTES {
            return Ok(None);
        }
        if self.latest_content()?.as_deref() == Some(content) {
            return Ok(None);
        }

        self.conn
            .execute(
                "INSERT INTO history (content, is_pinned, created_at) VALUES (?1, 0, ?2)",
                params![content, created_at_ms],
            )
            .map_err(|e| format!("履歴の保存に失敗: {e}"))?;

        let id = self.conn.last_insert_rowid();
        Ok(Some(HistoryEntry {
            id,
            content: content.to_string(),
            is_pinned: false,
            created_at: created_at_ms,
        }))
    }

    /// 履歴一覧をピン留め優先・新しい順で取得する。
    /// 検索クエリが指定されている場合は `LIKE`（エスケープ済み）で部分一致検索する。
    pub fn list(&self, query: Option<&str>, limit: usize) -> Result<Vec<HistoryEntry>, String> {
        let clamped_limit = limit.clamp(1, MAX_LIST_LIMIT) as i64;
        let normalized_query = query.map(str::trim).filter(|q| !q.is_empty());

        let mut entries = Vec::new();
        if let Some(q) = normalized_query {
            let pattern = format!("%{}%", escape_like_pattern(q));
            let mut stmt = self
                .conn
                .prepare(
                    r#"
                    SELECT id, content, is_pinned, created_at
                    FROM history
                    WHERE content LIKE ?1 ESCAPE '\'
                    ORDER BY is_pinned DESC, created_at DESC, id DESC
                    LIMIT ?2
                    "#,
                )
                .map_err(|e| format!("検索クエリの準備に失敗: {e}"))?;

            let rows = stmt
                .query_map(params![pattern, clamped_limit], row_to_entry)
                .map_err(|e| format!("検索クエリの実行に失敗: {e}"))?;
            for row in rows {
                entries.push(row.map_err(|e| format!("検索結果の読み取りに失敗: {e}"))?);
            }
        } else {
            let mut stmt = self
                .conn
                .prepare(
                    r#"
                    SELECT id, content, is_pinned, created_at
                    FROM history
                    ORDER BY is_pinned DESC, created_at DESC, id DESC
                    LIMIT ?1
                    "#,
                )
                .map_err(|e| format!("一覧クエリの準備に失敗: {e}"))?;

            let rows = stmt
                .query_map(params![clamped_limit], row_to_entry)
                .map_err(|e| format!("一覧クエリの実行に失敗: {e}"))?;
            for row in rows {
                entries.push(row.map_err(|e| format!("一覧結果の読み取りに失敗: {e}"))?);
            }
        }

        Ok(entries)
    }

    /// 指定 ID のテキスト本文を取得する。存在しない場合は `Ok(None)`。
    pub fn get_content_by_id(&self, id: i64) -> Result<Option<String>, String> {
        self.conn
            .query_row(
                "SELECT content FROM history WHERE id = ?1",
                params![id],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(|e| format!("履歴本文の取得に失敗: {e}"))
    }

    /// 指定 ID のピン留め状態をトグルし、更新後の状態を返す。
    /// 対象が存在しない場合は `Ok(None)`。
    pub fn toggle_pin(&self, id: i64) -> Result<Option<bool>, String> {
        let current: Option<i64> = self
            .conn
            .query_row(
                "SELECT is_pinned FROM history WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| format!("ピン状態の取得に失敗: {e}"))?;

        let Some(flag) = current else {
            return Ok(None);
        };
        let next = if flag == 0 { 1 } else { 0 };
        self.conn
            .execute(
                "UPDATE history SET is_pinned = ?1 WHERE id = ?2",
                params![next, id],
            )
            .map_err(|e| format!("ピン状態の更新に失敗: {e}"))?;
        Ok(Some(next == 1))
    }

    /// 指定 ID の履歴を単体削除する。削除された場合 `true`。
    pub fn delete(&self, id: i64) -> Result<bool, String> {
        let affected = self
            .conn
            .execute("DELETE FROM history WHERE id = ?1", params![id])
            .map_err(|e| format!("履歴の削除に失敗: {e}"))?;
        Ok(affected > 0)
    }

    /// 履歴を一括削除する。`include_pinned == false` の場合はピン留め済み項目を残す。
    pub fn clear(&self, include_pinned: bool) -> Result<usize, String> {
        let affected = if include_pinned {
            self.conn
                .execute("DELETE FROM history", [])
                .map_err(|e| format!("履歴の全消去に失敗: {e}"))?
        } else {
            self.conn
                .execute("DELETE FROM history WHERE is_pinned = 0", [])
                .map_err(|e| format!("非ピン留め履歴の消去に失敗: {e}"))?
        };
        Ok(affected)
    }
}

fn row_to_entry(row: &rusqlite::Row<'_>) -> rusqlite::Result<HistoryEntry> {
    let pinned: i64 = row.get(2)?;
    Ok(HistoryEntry {
        id: row.get(0)?,
        content: row.get(1)?,
        is_pinned: pinned != 0,
        created_at: row.get(3)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suppresses_consecutive_duplicate_but_allows_non_consecutive() {
        let store = HistoryStore::open_in_memory().expect("open");
        assert!(store.insert_if_new("alpha", 1000).expect("ins").is_some());
        assert!(store.insert_if_new("alpha", 1001).expect("dup").is_none());
        assert!(store.insert_if_new("beta", 1002).expect("ins").is_some());
        assert!(store.insert_if_new("alpha", 1003).expect("ins").is_some());

        let items = store.list(None, DEFAULT_LIST_LIMIT).expect("list");
        let contents: Vec<&str> = items.iter().map(|i| i.content.as_str()).collect();
        assert_eq!(contents, vec!["alpha", "beta", "alpha"]);
    }

    #[test]
    fn orders_pinned_entries_first_then_newest() {
        let store = HistoryStore::open_in_memory().expect("open");
        let first = store.insert_if_new("first", 100).expect("ins").unwrap();
        store.insert_if_new("second", 200).expect("ins").unwrap();
        store.insert_if_new("third", 300).expect("ins").unwrap();

        assert_eq!(store.toggle_pin(first.id).expect("pin"), Some(true));
        let items = store.list(None, DEFAULT_LIST_LIMIT).expect("list");
        let contents: Vec<&str> = items.iter().map(|i| i.content.as_str()).collect();
        assert_eq!(contents, vec!["first", "third", "second"]);

        // 最新判定はピン留めを跨いで時系列上の直前（third）を見る
        assert_eq!(store.latest_content().expect("latest").as_deref(), Some("third"));
    }

    #[test]
    fn escapes_like_wildcards_in_search() {
        let store = HistoryStore::open_in_memory().expect("open");
        store.insert_if_new("100% done", 100).expect("ins").unwrap();
        store.insert_if_new("1000 done", 101).expect("ins").unwrap();
        store.insert_if_new("a_b_c", 102).expect("ins").unwrap();
        store.insert_if_new("axbxc", 103).expect("ins").unwrap();
        store.insert_if_new(r"C:\tmp", 104).expect("ins").unwrap();

        let pct = store.list(Some("100%"), 100).expect("pct");
        assert_eq!(pct.len(), 1);
        assert_eq!(pct[0].content, "100% done");

        let us = store.list(Some("a_b"), 100).expect("us");
        assert_eq!(us.len(), 1);
        assert_eq!(us[0].content, "a_b_c");

        let bs = store.list(Some(r":\t"), 100).expect("bs");
        assert_eq!(bs.len(), 1);
        assert_eq!(bs[0].content, r"C:\tmp");
    }

    #[test]
    fn clear_preserves_pinned_by_default_and_deletes_all_with_flag() {
        let store = HistoryStore::open_in_memory().expect("open");
        let a = store.insert_if_new("keep", 100).expect("ins").unwrap();
        let b = store.insert_if_new("drop-1", 101).expect("ins").unwrap();
        store.insert_if_new("drop-2", 102).expect("ins").unwrap();
        store.toggle_pin(a.id).expect("pin");

        assert!(store.delete(b.id).expect("delete"));
        assert!(!store.delete(b.id).expect("delete again"));

        assert_eq!(store.clear(false).expect("clear non-pinned"), 1);
        let remaining = store.list(None, 100).expect("list");
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].content, "keep");

        assert_eq!(store.clear(true).expect("clear all"), 1);
        assert!(store.list(None, 100).expect("list").is_empty());
    }

    #[test]
    fn enforces_max_limit_and_size_guard() {
        let store = HistoryStore::open_in_memory().expect("open");
        let too_large = "x".repeat(MAX_ENTRY_BYTES + 1);
        assert!(store.insert_if_new(&too_large, 1).expect("too large").is_none());
        assert!(store.insert_if_new("   ", 2).expect("whitespace").is_none());

        for i in 0..5 {
            store.insert_if_new(&format!("item-{i}"), i).expect("ins");
        }
        assert_eq!(store.list(None, 2).expect("limit").len(), 2);
    }
}
