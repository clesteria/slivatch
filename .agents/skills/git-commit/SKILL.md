---
name: git-commit
description: >-
  Use this skill when the user asks to stage changes, create a git commit,
  or merge a branch in this repository.
---

# Git コミット規約

このリポジトリでコミットを作成する際は、以下の手順とメッセージ規約に従う。

## 事前確認手順

1. `git status` と `git diff`（ステージ済みは `git diff --cached`）で変更対象を確認し、無関係なファイルや機密情報（`.env`、鍵、実データの DB ファイル等）が含まれていないか検証する。
2. 変更対象に応じてコミット前に検証を実行し、パスすることを確認する（ドキュメントのみの修正時は省略可）。
   - **フロントエンド変更時（`src/` 等）**:
     - `npm test`
     - `npm run build`
   - **Rust / Tauri バックエンド変更時（`src-tauri/` 等）**:
     - `cargo test --manifest-path src-tauri/Cargo.toml`
     - `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets`
3. 1 コミット 1 関心事を基本とし、関連する変更だけをステージする（`git add <paths>`）。

## コミットメッセージ形式

Conventional Commits に準拠し、英語・命令形で記述する。

```text
<type>(<scope>): <imperative summary>
```

- **主な `type`**:
  - `feat`: 新機能追加
  - `fix`: バグ修正
  - `docs`: ドキュメント（`spec.md`, `docs/backlog/`, `docs/tasks/`, `docs/design_spec.md`, `README*` 等）
  - `perf`: パフォーマンス・メモリ使用量・起動速度改善
  - `refactor`: 振る舞いを変えない整理
  - `test`: テストの追加・修正
  - `ci` / `build` / `chore`: CI 設定・ビルド・雑務
- **主な `scope` 例**:
  - `core`, `clipboard`, `store`, `search`, `config`, `tray`, `cli`, `ipc`, `ui`, `tauri`, `linux`, `macos`, `build`, `backlog`
- **例**:
  - `feat(clipboard): ignore entries marked as concealed on macOS`
  - `fix(linux): fall back cleanly when Wayland clipboard watch is unavailable`
  - `docs(backlog): add global shortcut conflict handling items`

## マージコミット規約

ブランチを `main` 等へ統合する際は、`--no-ff` でマージコミットを作成し、メッセージは Conventional Commits ではなく Git 標準形式（`--no-edit` 相当）で記述する。

```text
Merge branch '<branch>'
```

- **例**:
  - `Merge branch 'v0.1.1'`
  - `Merge branch 'fix/wayland-focus'`
