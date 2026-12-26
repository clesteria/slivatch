import { invoke } from "@tauri-apps/api/core";
import type { HistoryEntry, UiConfig } from "../domain/types";

/** 履歴一覧（ピン留め優先・最大100件）を取得する */
export function listHistory(query?: string, limit = 100): Promise<HistoryEntry[]> {
  return invoke<HistoryEntry[]>("list_history", { query: query ?? null, limit });
}

/** 指定 ID の項目を現在のクリップボードへコピーし、ポップアップを非表示にする */
export function selectAndCopyEntry(id: number): Promise<void> {
  return invoke<void>("select_and_copy_entry", { id });
}

/** 指定 ID のピン留め状態をトグルする */
export function togglePinEntry(id: number): Promise<boolean> {
  return invoke<boolean>("toggle_pin_entry", { id });
}

/** 指定 ID の履歴を単体削除する */
export function deleteHistoryEntry(id: number): Promise<boolean> {
  return invoke<boolean>("delete_history_entry", { id });
}

/** フォント設定等の最小 UI 設定を取得する */
export function getUiConfig(): Promise<UiConfig> {
  return invoke<UiConfig>("get_ui_config");
}

/** ポップアップウィンドウを非表示にする */
export function hidePopup(): Promise<void> {
  return invoke<void>("hide_popup");
}
