/** SQLite に保存されるクリップボード履歴 1 件 */
export interface HistoryEntry {
  id: number;
  content: string;
  is_pinned: boolean;
  created_at: number;
}

/** フロントエンドへ反映する最小 UI 設定 */
export interface UiConfig {
  font_family: string;
  font_size_px: number;
}
