use std::env;
use std::path::PathBuf;

pub const APP_DIR_NAME: &str = "clip-history";
pub const CONFIG_FILE_NAME: &str = "config.toml";
pub const DB_FILE_NAME: &str = "history.db";

/// アプリが参照する設定・データディレクトリのパス一式。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub config_file: PathBuf,
    pub data_dir: PathBuf,
    pub db_file: PathBuf,
}

/// XDG Base Directory 仕様に従ってパスを解決する純粋関数。
/// OS 標準API（`dirs::config_dir()` 等）は macOS で `~/Library/Application Support` を返すため使用しない。
pub fn resolve_paths_from_env(
    xdg_config_home: Option<&str>,
    xdg_data_home: Option<&str>,
    home: Option<&str>,
) -> Result<AppPaths, String> {
    let config_base = resolve_xdg_base(xdg_config_home, home, ".config")
        .ok_or_else(|| "設定ディレクトリを解決できない（XDG_CONFIG_HOME / HOME が未設定）".to_string())?;
    let data_base = resolve_xdg_base(xdg_data_home, home, ".local/share")
        .ok_or_else(|| "データディレクトリを解決できない（XDG_DATA_HOME / HOME が未設定）".to_string())?;

    let config_dir = config_base.join(APP_DIR_NAME);
    let data_dir = data_base.join(APP_DIR_NAME);

    Ok(AppPaths {
        config_file: config_dir.join(CONFIG_FILE_NAME),
        db_file: data_dir.join(DB_FILE_NAME),
        config_dir,
        data_dir,
    })
}

/// 現在のプロセス環境変数から `AppPaths` を解決する。
pub fn resolve_paths() -> Result<AppPaths, String> {
    let xdg_config = env::var("XDG_CONFIG_HOME").ok();
    let xdg_data = env::var("XDG_DATA_HOME").ok();
    let home = env::var("HOME").ok();
    resolve_paths_from_env(
        xdg_config.as_deref(),
        xdg_data.as_deref(),
        home.as_deref(),
    )
}

fn resolve_xdg_base(xdg_value: Option<&str>, home: Option<&str>, fallback_suffix: &str) -> Option<PathBuf> {
    if let Some(val) = xdg_value {
        let trimmed = val.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    let home_dir = home?.trim();
    if home_dir.is_empty() {
        return None;
    }
    Some(PathBuf::from(home_dir).join(fallback_suffix))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_xdg_env_when_both_set() {
        let paths = resolve_paths_from_env(
            Some("/tmp/xdg-config"),
            Some("/tmp/xdg-data"),
            Some("/Users/tester"),
        )
        .expect("解決成功");
        assert_eq!(paths.config_dir, PathBuf::from("/tmp/xdg-config/clip-history"));
        assert_eq!(paths.config_file, PathBuf::from("/tmp/xdg-config/clip-history/config.toml"));
        assert_eq!(paths.data_dir, PathBuf::from("/tmp/xdg-data/clip-history"));
        assert_eq!(paths.db_file, PathBuf::from("/tmp/xdg-data/clip-history/history.db"));
    }

    #[test]
    fn falls_back_to_home_when_xdg_unset_or_empty() {
        let paths = resolve_paths_from_env(None, Some("   "), Some("/Users/tester"))
            .expect("解決成功");
        assert_eq!(paths.config_dir, PathBuf::from("/Users/tester/.config/clip-history"));
        assert_eq!(paths.data_dir, PathBuf::from("/Users/tester/.local/share/clip-history"));
    }

    #[test]
    fn returns_error_when_xdg_and_home_missing() {
        let err = resolve_paths_from_env(None, None, None).expect_err("エラーになるべき");
        assert!(err.contains("HOME"));
    }
}
