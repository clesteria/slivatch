use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

pub const DEFAULT_SHORTCUT: &str = "CommandOrControl+Shift+V";
pub const DEFAULT_POLL_INTERVAL_MS: u64 = 300;
pub const DEFAULT_WINDOW_WIDTH: u32 = 600;
pub const DEFAULT_WINDOW_HEIGHT: u32 = 400;
pub const DEFAULT_FONT_FAMILY: &str = "monospace";
pub const DEFAULT_FONT_SIZE_PX: u32 = 14;

/// 初回起動時に書き出すデフォルト `config.toml` テンプレート。
pub const DEFAULT_CONFIG_TOML: &str = r#"# 履歴メニューを呼び出すグローバルショートカット
# 修飾キー: CommandOrControl (または Cmd / Ctrl), Shift, Alt, Super
shortcut = "CommandOrControl+Shift+V"

# クリップボード監視間隔（ミリ秒）
poll_interval_ms = 300

# ポップアップウィンドウのサイズ
window_width = 600
window_height = 400

# フォント設定（CSSの font-family / font-size としてそのまま適用可能な形式）
font_family = "monospace"
font_size_px = 14

# 履歴保存から除外するアプリ一覧
# - macOS: Bundle ID（例: "com.1password.1password"）
# - Linux (X11): WM_CLASS（大文字小文字を区別しない）
# - Linux (Wayland): コンポジタ制約により取得できない場合は除外対象外（ベストエフォート）
# ※ OSの機密情報フラグに基づく除外は常時有効とし、この設定では無効化できない
excluded_apps = []
"#;

/// アプリ設定構造体。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub shortcut: String,
    pub poll_interval_ms: u64,
    pub window_width: u32,
    pub window_height: u32,
    pub font_family: String,
    pub font_size_px: u32,
    pub excluded_apps: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            shortcut: DEFAULT_SHORTCUT.to_string(),
            poll_interval_ms: DEFAULT_POLL_INTERVAL_MS,
            window_width: DEFAULT_WINDOW_WIDTH,
            window_height: DEFAULT_WINDOW_HEIGHT,
            font_family: DEFAULT_FONT_FAMILY.to_string(),
            font_size_px: DEFAULT_FONT_SIZE_PX,
            excluded_apps: Vec::new(),
        }
    }
}

/// 設定ファイル読み込み結果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigLoadResult {
    pub config: Config,
    pub error: Option<String>,
    pub created_default: bool,
}

/// 設定値の妥当性を検証する。
pub fn validate_config(cfg: &Config) -> Result<(), String> {
    if cfg.shortcut.trim().is_empty() {
        return Err("shortcut が空".to_string());
    }
    if cfg.poll_interval_ms == 0 {
        return Err("poll_interval_ms は 1 以上を指定する必要がある".to_string());
    }
    if cfg.window_width == 0 || cfg.window_height == 0 {
        return Err("window_width / window_height は 1 以上を指定する必要がある".to_string());
    }
    if cfg.font_family.trim().is_empty() {
        return Err("font_family が空".to_string());
    }
    if cfg.font_size_px == 0 {
        return Err("font_size_px は 1 以上を指定する必要がある".to_string());
    }
    Ok(())
}

/// TOML 文字列をパースして検証する。
pub fn parse_and_validate(content: &str) -> Result<Config, String> {
    let cfg: Config =
        toml::from_str(content).map_err(|e| format!("config.toml のパースに失敗: {e}"))?;
    validate_config(&cfg)?;
    Ok(cfg)
}

/// 設定ファイルを読み込む。
/// - ファイルが存在しない場合はデフォルトテンプレートを生成する。
/// - パース失敗や不正値の場合は既存ファイルを上書きせず、`fallback`（初回起動時はデフォルト）を維持してエラー概要を返す。
pub fn load_or_create_config(path: &Path, fallback: Option<&Config>) -> ConfigLoadResult {
    if !path.exists() {
        if let Some(parent) = path.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                return ConfigLoadResult {
                    config: fallback.cloned().unwrap_or_default(),
                    error: Some(format!("設定ディレクトリの作成に失敗: {e}")),
                    created_default: false,
                };
            }
        }
        if let Err(e) = fs::write(path, DEFAULT_CONFIG_TOML) {
            return ConfigLoadResult {
                config: fallback.cloned().unwrap_or_default(),
                error: Some(format!("デフォルト config.toml の生成に失敗: {e}")),
                created_default: false,
            };
        }
        return ConfigLoadResult {
            config: Config::default(),
            error: None,
            created_default: true,
        };
    }

    let content = match fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) => {
            return ConfigLoadResult {
                config: fallback.cloned().unwrap_or_default(),
                error: Some(format!("config.toml の読み込みに失敗: {e}")),
                created_default: false,
            };
        }
    };

    match parse_and_validate(&content) {
        Ok(cfg) => ConfigLoadResult {
            config: cfg,
            error: None,
            created_default: false,
        },
        Err(err) => ConfigLoadResult {
            config: fallback.cloned().unwrap_or_default(),
            error: Some(err),
            created_default: false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn default_template_is_valid() {
        let cfg = parse_and_validate(DEFAULT_CONFIG_TOML).expect("デフォルト TOML は有効であるべき");
        assert_eq!(cfg, Config::default());
    }

    #[test]
    fn rejects_invalid_values() {
        assert!(parse_and_validate("poll_interval_ms = 0").is_err());
        assert!(parse_and_validate("window_width = 0").is_err());
        assert!(parse_and_validate("window_height = 0").is_err());
        assert!(parse_and_validate("font_size_px = 0").is_err());
        assert!(parse_and_validate("shortcut = \"   \"").is_err());
        assert!(parse_and_validate("font_family = \"\"").is_err());
    }

    #[test]
    fn creates_default_file_when_missing() {
        let dir = tempdir().expect("tempdir 作成成功");
        let path = dir.path().join("clip-history/config.toml");

        let result = load_or_create_config(&path, None);
        assert!(result.created_default);
        assert!(result.error.is_none());
        assert_eq!(result.config, Config::default());
        assert!(path.exists());
    }

    #[test]
    fn preserves_invalid_file_and_uses_fallback() {
        let dir = tempdir().expect("tempdir 作成成功");
        let path = dir.path().join("config.toml");
        let broken = "poll_interval_ms = 0\n";
        fs::write(&path, broken).expect("書き込み成功");

        let prev = Config {
            font_size_px: 18,
            ..Config::default()
        };
        let result = load_or_create_config(&path, Some(&prev));
        assert!(result.error.is_some());
        assert_eq!(result.config.font_size_px, 18);
        assert_eq!(fs::read_to_string(&path).expect("読込成功"), broken);
    }

    #[test]
    fn parses_partial_toml_with_defaults() {
        let cfg = parse_and_validate("excluded_apps = [\"com.1password.1password\"]")
            .expect("部分指定も有効であるべき");
        assert_eq!(cfg.shortcut, DEFAULT_SHORTCUT);
        assert_eq!(cfg.excluded_apps, vec!["com.1password.1password"]);
    }
}
