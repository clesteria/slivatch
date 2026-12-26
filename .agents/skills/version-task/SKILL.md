---
name: version-task
description: >-
  Use this skill when the user asks to create, plan, or execute a version task
  under docs/tasks/vX.Y.Z/.
---

# Version タスク設計・進行ルール

`docs/tasks/vX.Y.Z/` 配下のタスク定義作成および実装進行は、以下のルール・テンプレートに従う。

## ファイル配置と命名

- **ディレクトリ**: プロジェクトのバージョニング基準（`spec.md` / `docs/design_spec.md` 等で定義）に従い、`docs/tasks/v<X>.<Y>.<Z>/`（例: `docs/tasks/v0.1.1/`, `docs/tasks/v0.2.0/`）に直接配置する。
  - `MAJOR`: 抜本的なアーキテクチャ変更、アプリ全体の概念・構造の作り直し
  - `MINOR`: まとまった新機能の追加、新しい操作体系・モード・対応形式の導入
  - `PATCH`: バグ修正、既存機能の使い勝手・配置・見た目の調整（直近リリースの補足・磨き込みを含む）
- **複数タスクの同梱**: 1 つのリリースバージョン（PATCH や MINOR）に複数の関連・独立タスクを含める場合は、同じ `docs/tasks/vX.Y.Z/` 配下に連番で複数ファイルを配置してよい（コミットは 1 関心事単位で分ける）。
- **バージョン未確定時の扱い**: 対象バージョンが未確定の課題・検討事項は `docs/backlog/` 直下に置き、バージョンを決めてから `docs/tasks/vX.Y.Z/` へ振り分ける。
- **ファイル名**: `<NN>_<snake_case>.md`（`NN` は 2 桁ゼロ埋め連番。例: `01_exclude_concealed_entries.md`）
- **小規模保守タスクの扱い**: 軽微なバグ修正・依存更新・単発リファクタリング等ではタスクファイルを作成せず、コミット単位で完結させてよい。

## タスク仕様書テンプレート

```markdown
# Task <NN>: <日本語タイトル>

## 目的

<解決したい課題と達成目標を 1〜3 文で記述>

## 要件・仕様

- **<項目名>**
  - <具体的な仕様・変更対象ファイル・実装方針>
  - <Linux（Wayland / X11）/ macOS での差分やフォールバックがあれば明記>

## 完了条件

- <検証可能な受け入れ条件>
- 変更対象に対応するテストおよびビルドがパスすること。
- OS 固有の挙動・IPC 契約・永続化を変更した場合は、対象 OS での手動確認または結合テストが完了していること。
```

## 進行・同期ルール

1. **バックログの整理**: `docs/backlog/` から昇格させてタスク化した項目は、重複管理を防ぐため元の `docs/backlog/<name>.md` を削除する。
2. **仕様先行と実装分離**: 新規機能やまとまった改修では、タスク定義の追加（`docs/tasks/vX.Y.Z/`）と実装コミットを分けて管理するのを基本とする。
3. **設計書の同期**: アーキテクチャ・データモデル・IPC コマンド・Capabilities・セキュリティ仕様に影響する変更を行った場合は、`spec.md`（および `docs/design_spec.md` / `README` が存在する場合は合わせて）更新する。
4. **完了検証**: 実装完了時は変更範囲に応じて以下を実行して確認する。
   - **フロントエンド変更時**: `npm test` / `npm run build`
   - **Rust / Tauri バックエンド変更時**: `cargo test --manifest-path src-tauri/Cargo.toml` / `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets`
   - **OS 固有挙動・ウィンドウ制御・クリップボード連携変更時**: 実機（Linux / macOS）での基本操作（常駐・履歴取得・呼び戻し・クリップボード格納・除外）を確認する。
