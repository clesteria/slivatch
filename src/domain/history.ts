/** 現在のキーボードフォーカス領域 */
export type FocusZone = "search" | "list";

/** キー入力から導出する UI アクション */
export type KeyAction =
  | "noop"
  | "move_down"
  | "move_up"
  | "select_confirm"
  | "toggle_pin"
  | "delete_item"
  | "close";

export interface KeyActionInput {
  key: string;
  isComposing: boolean;
  focusZone: FocusZone;
  hasSelection: boolean;
  listLength: number;
}

/**
 * IME 変換中（macOS WKWebView の `keyCode === 229` / `Process` 含む）かを判定する。
 */
export function isImeComposingEvent(input: {
  isComposing: boolean;
  key: string;
  keyCode?: number;
}): boolean {
  return input.isComposing || input.key === "Process" || input.keyCode === 229;
}

/**
 * キー入力とフォーカス状態から実行すべきアクションを決定する純粋関数。
 * - IME 変換中（isComposing === true）は Enter / Esc / ArrowUp / ArrowDown を発火させない。
 * - 検索入力欄にフォーカスがある間は p / Delete を通常文字入力として扱う。
 */
export function resolveKeyAction(input: KeyActionInput): KeyAction {
  const { key, isComposing, focusZone, hasSelection, listLength } = input;

  if (isComposing) {
    return "noop";
  }

  switch (key) {
    case "Escape":
      return "close";
    case "ArrowDown":
      return listLength > 0 ? "move_down" : "noop";
    case "ArrowUp":
      return listLength > 0 ? "move_up" : "noop";
    case "Enter":
      return hasSelection ? "select_confirm" : "noop";
    case "p":
      return focusZone === "list" && hasSelection ? "toggle_pin" : "noop";
    case "Delete":
      return focusZone === "list" && hasSelection ? "delete_item" : "noop";
    default:
      return "noop";
  }
}

/**
 * 選択インデックスを範囲内に収めながら移動する。
 * リストが空の場合は -1 を返す。
 */
export function computeNextIndex(currentIndex: number, delta: number, length: number): number {
  if (length <= 0) {
    return -1;
  }
  if (currentIndex < 0) {
    return delta >= 0 ? 0 : length - 1;
  }
  const next = currentIndex + delta;
  if (next < 0) {
    return 0;
  }
  if (next >= length) {
    return length - 1;
  }
  return next;
}

/**
 * 単体削除後の次の選択インデックスを計算する。
 */
export function computeIndexAfterDelete(
  currentIndex: number,
  deletedIndex: number,
  newLength: number,
): number {
  if (newLength <= 0) {
    return -1;
  }
  if (deletedIndex < currentIndex) {
    return currentIndex - 1;
  }
  if (currentIndex >= newLength) {
    return newLength - 1;
  }
  return Math.max(0, currentIndex);
}

/**
 * 履歴テキストを 1 行プレビュー用に整形する。
 * 改行・タブ・連続空白を単一スペースに畳み、必要なら末尾を切り詰める。
 */
export function formatEntryPreview(content: string, maxChars = 160): string {
  const normalized = content.replace(/\s+/g, " ").trim();
  if (normalized.length <= maxChars) {
    return normalized;
  }
  return `${normalized.slice(0, maxChars)}…`;
}
