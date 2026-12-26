---
name: version-close
description: >-
  Use this skill when the user asks to wrap up or close a version release (code
  cleanup and refactoring check, build/test/lint/audit verification, docs and
  version sync, and commits).
---

# Version 締めくくり手順

対象バージョン（`docs/tasks/vX.Y.Z/`）の実装タスク完了後、`main` へのマージ前（またはリリース完了時）に行う締めくくり作業は、以下の順序で実施する。各コミットの作成は [git-commit](../git-commit/SKILL.md) の規約に従う。

## 手順

1. **不要コード・テストの整備、リファクタリング確認**
   - 当該バージョンの変更差分・追加ファイルを確認し、未使用の state・関数・import などの不要コードや重複ロジックがないか点検する。
   - **未参照エクスポート・デッドコード監査**: 変更ファイルだけでなく、過去の仕様変更・機能削除で取り残された未参照の `export` / `pub` アイテムや未使用ファイルがないかを確認する。
   - **規約・セキュリティ監査（二段構え）**:
     - **毎バージョン（PATCH 含む）— 機械的全走査**: lint・静的解析に加え、`git grep` 等で以下を確認する。
       - レイヤ違反（フロント純粋層からの DOM / UI ランタイム API の import、Rust コアロジックからの `tauri` / OS 固有依存の混入）
       - セキュリティ（フロントの `innerHTML`, `outerHTML`, `dangerouslySetInnerHTML`, `eval`, `new Function`、およびクリップボード内容のログ出力）
       - `src-tauri/capabilities/` に不要な権限が増えていないか
     - **毎バージョン（PATCH 含む）— 変更差分の意味点検**:
       - 変更箇所が `AGENTS.md` の規約および既存モジュールと同等の責務分離・エラー処理方針に沿っているかを確認する。
       - 呼び戻し UI のキーボード操作・フォーカス管理・ARIA 属性が崩れていないかを確認する。
     - **MINOR リリース時（`vX.Y.0`）— 意味的な全体監査**: 既存コード全体を対象に、責務肥大化・OS 分岐の散らばり・ARIA / キーボード操作の一貫性を棚卸しする。
   - **テスト形骸化監査**:
     - 毎バージョン（PATCH 含む）: 当該バージョンで追加・変更したテストを対象に、弱いアサーション・`if` 分岐による検証スキップ・エラー握りつぶし等がないか点検する。
     - MINOR リリース時（`vX.Y.0`）: 既存を含む全テストファイルを対象に、仕様変更に追従できていないテストがないか棚卸しする。
2. **ビルド・テスト・lint・フォーマット・脆弱性チェックの実行（1 回目）**
   - 以下を実行し、エラーおよび既知脆弱性がないことを確認する（未導入のコマンドは導入後に有効化する）。
     - **フロントエンド**:
       - `npm run format:check`
       - `npm run lint`
       - `npm test`
       - `npm run build`
       - `npm audit`（脆弱性が検出された場合は `npm audit --omit=dev` で影響有無を切り分け、即時対応しないものはバックログ化する）
     - **Rust / Tauri バックエンド**:
       - `cargo fmt --manifest-path src-tauri/Cargo.toml --check`
       - `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets`
       - `cargo test --manifest-path src-tauri/Cargo.toml`
       - `cargo audit`（`cargo-audit` 導入済みの場合）
     - **更新状況確認（MINOR リリース時のみ）**: `npm outdated` / `cargo outdated`（導入済みの場合）を実行し、必要なら別タスクまたはバックログ化する。
   - **OS 別スモーク確認**: Linux（Wayland / X11）および macOS で、常駐・クリップボード取得・呼び戻し・選択してクリップボードへ格納・機密除外の基本動作を確認する。
3. **コード確認・整備のコミット作成**
   - 手順 1 で変更が発生した場合のみ、関連変更をステージしてコミットを作成する（変更がなければスキップする）。
4. **ドキュメント・バージョン情報の反映**
   - 当該バージョンでの追加・更新内容から反映すべき事項を確認し、必要に応じて以下を更新する。
     - バージョン番号の整合（`package.json`、`src-tauri/Cargo.toml`、`src-tauri/tauri.conf.json`）
     - `README*`
     - `spec.md`（および `docs/design_spec.md` が存在する場合はその内容）
5. **ビルド・テスト・lint・フォーマットの実行（2 回目）**
   - 手順 4 の更新を含めて問題がないか確認するため、変更範囲に対応するチェック（手順 2 のうち該当するもの）を再実行する。
6. **ドキュメント更新のコミット作成**
   - 手順 4 で変更が発生した場合のみ、関連変更をステージしてコミットを作成する（変更がなければスキップする）。
