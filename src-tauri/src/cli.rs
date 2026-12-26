use crate::adapter::{default_clipboard_backend, ClipboardBackend};
use crate::core::paths::resolve_paths;
use crate::core::store::{HistoryStore, DEFAULT_LIST_LIMIT, MAX_LIST_LIMIT};

const USAGE: &str = "\
使用方法: clip-history <コマンド> [オプション]

引数なしで起動するとシステムトレイ常駐 GUI として起動する。

コマンド:
  list [--query <文字列>] [--limit <件数>] [--json]
      履歴を一覧表示する（既定: 100件、最大: 500件）
  copy <id>
      指定 ID の履歴を現在のクリップボードへ書き込む
  pin <id>
      指定 ID のピン留め状態をトグルする
  delete <id>
      指定 ID の履歴を削除する
  clear [--force]
      履歴を一括削除する（--force 未指定時はピン留め済み項目を残す）
  help, -h, --help
      このヘルプを表示する
";

/// 非 GUI 操作用 CLI サブコマンド。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliCommand {
    List {
        query: Option<String>,
        limit: usize,
        json: bool,
    },
    Copy {
        id: i64,
    },
    Pin {
        id: i64,
    },
    Delete {
        id: i64,
    },
    Clear {
        force: bool,
    },
    Help,
}

/// 引数配列（実行ファイル名を除いたもの）をパースする。
/// GUI 起動すべき場合は `Ok(None)` を返す。
pub fn parse_args(args: &[String]) -> Result<Option<CliCommand>, String> {
    // macOS LaunchServices が付与する `-psn_*` は GUI 起動引数として無視する
    let filtered: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|arg| !arg.starts_with("-psn_"))
        .collect();

    let Some((&sub, rest)) = filtered.split_first() else {
        return Ok(None);
    };

    match sub {
        "help" | "-h" | "--help" => Ok(Some(CliCommand::Help)),
        "list" => parse_list_args(rest).map(Some),
        "copy" => parse_id_arg("copy", rest).map(|id| Some(CliCommand::Copy { id })),
        "pin" => parse_id_arg("pin", rest).map(|id| Some(CliCommand::Pin { id })),
        "delete" => parse_id_arg("delete", rest).map(|id| Some(CliCommand::Delete { id })),
        "clear" => parse_clear_args(rest).map(Some),
        other => Err(format!("不明なコマンド: {other}\n\n{USAGE}")),
    }
}

fn parse_list_args(args: &[&str]) -> Result<CliCommand, String> {
    let mut query: Option<String> = None;
    let mut limit: usize = DEFAULT_LIST_LIMIT;
    let mut json = false;
    let mut i = 0;

    while i < args.len() {
        match args[i] {
            "--json" => {
                json = true;
                i += 1;
            }
            "--query" | "-q" => {
                let value = args
                    .get(i + 1)
                    .ok_or_else(|| "--query には文字列を指定する必要がある".to_string())?;
                query = Some((*value).to_string());
                i += 2;
            }
            "--limit" | "-n" => {
                let raw = args
                    .get(i + 1)
                    .ok_or_else(|| "--limit には件数を指定する必要がある".to_string())?;
                let parsed = raw
                    .parse::<usize>()
                    .map_err(|_| format!("--limit の値が不正: {raw}"))?;
                if parsed == 0 || parsed > MAX_LIST_LIMIT {
                    return Err(format!(
                        "--limit は 1 から {MAX_LIST_LIMIT} の範囲で指定する必要がある"
                    ));
                }
                limit = parsed;
                i += 2;
            }
            other => return Err(format!("list の不明なオプション: {other}")),
        }
    }

    Ok(CliCommand::List { query, limit, json })
}

fn parse_id_arg(command: &str, args: &[&str]) -> Result<i64, String> {
    if args.len() != 1 {
        return Err(format!("{command} には <id> を 1 つ指定する必要がある"));
    }
    let id = args[0]
        .parse::<i64>()
        .map_err(|_| format!("{command} の ID が不正: {}", args[0]))?;
    if id <= 0 {
        return Err(format!("{command} の ID は 1 以上を指定する必要がある"));
    }
    Ok(id)
}

fn parse_clear_args(args: &[&str]) -> Result<CliCommand, String> {
    let mut force = false;
    for arg in args {
        match *arg {
            "--force" | "-f" => force = true,
            other => return Err(format!("clear の不明なオプション: {other}")),
        }
    }
    Ok(CliCommand::Clear { force })
}

/// 履歴ストアとクリップボードバックエンドに対してコマンドを実行し、出力文字列を返す。
pub fn execute_command(
    cmd: &CliCommand,
    store: &HistoryStore,
    clipboard: &dyn ClipboardBackend,
) -> Result<String, String> {
    match cmd {
        CliCommand::Help => Ok(USAGE.to_string()),
        CliCommand::List { query, limit, json } => {
            let entries = store.list(query.as_deref(), *limit)?;
            if *json {
                serde_json::to_string_pretty(&entries)
                    .map_err(|e| format!("JSON 出力の生成に失敗: {e}"))
            } else {
                Ok(format_entries_plain(&entries))
            }
        }
        CliCommand::Copy { id } => {
            let Some(content) = store.get_content_by_id(*id)? else {
                return Err(format!("指定 ID の履歴が見つからない: {id}"));
            };
            clipboard.write_text(&content)?;
            // 機密情報保護のためクリップボード本文は出力しない
            Ok(format!("ID {id} をクリップボードへコピーした"))
        }
        CliCommand::Pin { id } => {
            let Some(pinned) = store.toggle_pin(*id)? else {
                return Err(format!("指定 ID の履歴が見つからない: {id}"));
            };
            if pinned {
                Ok(format!("ID {id} をピン留めした"))
            } else {
                Ok(format!("ID {id} のピン留めを解除した"))
            }
        }
        CliCommand::Delete { id } => {
            if store.delete(*id)? {
                Ok(format!("ID {id} を削除した"))
            } else {
                Err(format!("指定 ID の履歴が見つからない: {id}"))
            }
        }
        CliCommand::Clear { force } => {
            let deleted = store.clear(*force)?;
            if *force {
                Ok(format!("ピン留めを含め {deleted} 件の履歴を削除した"))
            } else {
                Ok(format!("非ピン留めの履歴 {deleted} 件を削除した"))
            }
        }
    }
}

/// 引数が存在する場合に CLI モードで実行し、プロセス終了コードを返す。
/// GUI として起動すべき場合は `None` を返す。
pub fn try_run_cli(args: &[String]) -> Option<i32> {
    let cmd = match parse_args(args) {
        Ok(Some(c)) => c,
        Ok(None) => return None,
        Err(msg) => {
            eprintln!("{msg}");
            return Some(1);
        }
    };

    if matches!(cmd, CliCommand::Help) {
        print!("{USAGE}");
        return Some(0);
    }

    let paths = match resolve_paths() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("XDG パスの解決に失敗: {e}");
            return Some(1);
        }
    };
    let store = match HistoryStore::open(&paths.db_file) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("SQLite データベースの初期化に失敗: {e}");
            return Some(1);
        }
    };
    let clipboard = default_clipboard_backend();

    match execute_command(&cmd, &store, clipboard.as_ref()) {
        Ok(output) => {
            if !output.is_empty() {
                println!("{output}");
            }
            Some(0)
        }
        Err(e) => {
            eprintln!("{e}");
            Some(1)
        }
    }
}

fn format_entries_plain(entries: &[crate::core::store::HistoryEntry]) -> String {
    entries
        .iter()
        .map(|entry| {
            let pin_mark = if entry.is_pinned { "[PIN]" } else { "     " };
            let preview = format_single_line(&entry.content, 120);
            format!("{}\t{}\t{}", entry.id, pin_mark, preview)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn format_single_line(content: &str, max_chars: usize) -> String {
    let collapsed = content.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= max_chars {
        collapsed
    } else {
        let truncated: String = collapsed.chars().take(max_chars).collect();
        format!("{truncated}…")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct FakeClipboard {
        written: Mutex<Option<String>>,
    }

    impl FakeClipboard {
        fn new() -> Self {
            Self {
                written: Mutex::new(None),
            }
        }
    }

    impl ClipboardBackend for FakeClipboard {
        fn change_token(&self) -> Option<i64> {
            None
        }

        fn read_text(&self) -> Option<String> {
            None
        }

        fn write_text(&self, text: &str) -> Result<(), String> {
            *self.written.lock().unwrap() = Some(text.to_string());
            Ok(())
        }

        fn is_sensitive(&self) -> bool {
            false
        }

        fn active_app_id(&self) -> Option<String> {
            None
        }
    }

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|v| (*v).to_string()).collect()
    }

    #[test]
    fn returns_none_for_gui_launch_and_psn_flag() {
        assert_eq!(parse_args(&[]).expect("empty"), None);
        assert_eq!(parse_args(&s(&["-psn_0_12345"])).expect("psn"), None);
    }

    #[test]
    fn parses_all_subcommands_and_flags() {
        assert_eq!(
            parse_args(&s(&["list", "--query", "foo", "--limit", "10", "--json"])).expect("list"),
            Some(CliCommand::List {
                query: Some("foo".to_string()),
                limit: 10,
                json: true,
            })
        );
        assert_eq!(
            parse_args(&s(&["copy", "42"])).expect("copy"),
            Some(CliCommand::Copy { id: 42 })
        );
        assert_eq!(
            parse_args(&s(&["pin", "7"])).expect("pin"),
            Some(CliCommand::Pin { id: 7 })
        );
        assert_eq!(
            parse_args(&s(&["delete", "3"])).expect("delete"),
            Some(CliCommand::Delete { id: 3 })
        );
        assert_eq!(
            parse_args(&s(&["clear"])).expect("clear"),
            Some(CliCommand::Clear { force: false })
        );
        assert_eq!(
            parse_args(&s(&["clear", "--force"])).expect("clear force"),
            Some(CliCommand::Clear { force: true })
        );
        assert_eq!(
            parse_args(&s(&["--help"])).expect("help"),
            Some(CliCommand::Help)
        );
    }

    #[test]
    fn rejects_invalid_arguments() {
        assert!(parse_args(&s(&["unknown"])).is_err());
        assert!(parse_args(&s(&["list", "--limit", "0"])).is_err());
        assert!(parse_args(&s(&["list", "--limit", "501"])).is_err());
        assert!(parse_args(&s(&["copy"])).is_err());
        assert!(parse_args(&s(&["copy", "0"])).is_err());
        assert!(parse_args(&s(&["delete", "abc"])).is_err());
        assert!(parse_args(&s(&["clear", "--all"])).is_err());
    }

    #[test]
    fn executes_list_copy_pin_delete_and_clear() {
        let store = HistoryStore::open_in_memory().expect("open");
        let clipboard = FakeClipboard::new();
        let first = store.insert_if_new("secret-alpha", 100).unwrap().unwrap();
        let second = store.insert_if_new("beta\nline2", 200).unwrap().unwrap();

        let pin_out = execute_command(&CliCommand::Pin { id: first.id }, &store, &clipboard)
            .expect("pin");
        assert!(pin_out.contains("ピン留めした"));

        let list_out = execute_command(
            &CliCommand::List {
                query: None,
                limit: 10,
                json: false,
            },
            &store,
            &clipboard,
        )
        .expect("list");
        assert!(list_out.contains("[PIN]"));
        assert!(list_out.contains("beta line2"));

        let json_out = execute_command(
            &CliCommand::List {
                query: Some("beta".to_string()),
                limit: 10,
                json: true,
            },
            &store,
            &clipboard,
        )
        .expect("json");
        let parsed: serde_json::Value = serde_json::from_str(&json_out).expect("parse json");
        assert_eq!(parsed.as_array().unwrap().len(), 1);

        let copy_out = execute_command(&CliCommand::Copy { id: first.id }, &store, &clipboard)
            .expect("copy");
        // コピー出力に本文を含めないこと
        assert!(!copy_out.contains("secret-alpha"));
        assert_eq!(
            clipboard.written.lock().unwrap().as_deref(),
            Some("secret-alpha")
        );

        let clear_out =
            execute_command(&CliCommand::Clear { force: false }, &store, &clipboard)
                .expect("clear");
        assert!(clear_out.contains("1 件"));
        assert!(store.get_content_by_id(second.id).unwrap().is_none());
        assert!(store.get_content_by_id(first.id).unwrap().is_some());

        execute_command(&CliCommand::Clear { force: true }, &store, &clipboard)
            .expect("clear force");
        assert!(store.list(None, 10).unwrap().is_empty());
    }
}
