import { listen } from "@tauri-apps/api/event";
import {
  computeIndexAfterDelete,
  computeNextIndex,
  formatEntryPreview,
  isImeComposingEvent,
  resolveKeyAction,
  type FocusZone,
} from "./domain/history";
import type { HistoryEntry, UiConfig } from "./domain/types";
import {
  deleteHistoryEntry,
  getUiConfig,
  hidePopup,
  listHistory,
  selectAndCopyEntry,
  togglePinEntry,
} from "./ipc/client";

const LIST_LIMIT = 100;

let entries: HistoryEntry[] = [];
let selectedIndex = -1;
let searchRequestSeq = 0;

const searchInput = requireElement<HTMLInputElement>("search-input");
const statusBar = requireElement<HTMLDivElement>("status-bar");
const historyList = requireElement<HTMLUListElement>("history-list");

function requireElement<T extends HTMLElement>(id: string): T {
  const el = document.getElementById(id);
  if (!el) {
    throw new Error(`必須要素 #${id} が見つからない`);
  }
  return el as T;
}

function getCurrentFocusZone(): FocusZone {
  return document.activeElement === searchInput ? "search" : "list";
}

function setStatusMessage(message: string): void {
  statusBar.textContent = message;
}

function applyUiConfig(config: UiConfig): void {
  const root = document.documentElement;
  root.style.setProperty("--font-family", config.font_family);
  root.style.setProperty("--font-size", `${config.font_size_px}px`);
}

async function refreshConfig(): Promise<void> {
  try {
    const config = await getUiConfig();
    applyUiConfig(config);
  } catch (err) {
    setStatusMessage(`設定の取得に失敗: ${String(err)}`);
  }
}

async function refreshHistory(preserveSelectedId?: number): Promise<void> {
  const seq = ++searchRequestSeq;
  try {
    const query = searchInput.value;
    const fetched = await listHistory(query, LIST_LIMIT);
    if (seq !== searchRequestSeq) {
      return;
    }
    entries = fetched;
    setStatusMessage("");

    if (entries.length === 0) {
      selectedIndex = -1;
    } else if (preserveSelectedId !== undefined) {
      const idx = entries.findIndex((e) => e.id === preserveSelectedId);
      selectedIndex = idx >= 0 ? idx : Math.min(Math.max(selectedIndex, 0), entries.length - 1);
    } else {
      selectedIndex = 0;
    }
    renderList(false);
  } catch (err) {
    if (seq === searchRequestSeq) {
      setStatusMessage(`履歴の取得に失敗: ${String(err)}`);
    }
  }
}

function updateActiveDescendant(): void {
  if (selectedIndex >= 0 && selectedIndex < entries.length) {
    const activeId = `history-item-${entries[selectedIndex].id}`;
    searchInput.setAttribute("aria-activedescendant", activeId);
  } else {
    searchInput.removeAttribute("aria-activedescendant");
  }
}

function createPinIcon(): SVGSVGElement {
  const svgNs = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(svgNs, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("width", "14");
  svg.setAttribute("height", "14");
  svg.setAttribute("fill", "none");
  svg.setAttribute("stroke", "currentColor");
  svg.setAttribute("stroke-width", "2");
  svg.setAttribute("stroke-linecap", "round");
  svg.setAttribute("stroke-linejoin", "round");
  svg.setAttribute("aria-hidden", "true");

  const path = document.createElementNS(svgNs, "path");
  path.setAttribute(
    "d",
    "M12 17v5M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z",
  );
  svg.appendChild(path);
  return svg;
}

function renderList(focusSelectedItem: boolean): void {
  historyList.textContent = "";

  if (entries.length === 0) {
    const empty = document.createElement("li");
    empty.className = "empty-state";
    empty.textContent = searchInput.value.trim()
      ? "一致する履歴がない"
      : "履歴はまだない";
    historyList.appendChild(empty);
    updateActiveDescendant();
    return;
  }

  let elementToFocus: HTMLLIElement | null = null;

  entries.forEach((entry, index) => {
    const li = document.createElement("li");
    li.id = `history-item-${entry.id}`;
    li.className = "history-item";
    li.setAttribute("role", "option");
    li.setAttribute("aria-selected", index === selectedIndex ? "true" : "false");
    li.setAttribute("data-entry-id", String(entry.id));
    li.setAttribute("data-pinned", entry.is_pinned ? "true" : "false");
    li.setAttribute("data-index", String(index));
    li.tabIndex = index === selectedIndex ? 0 : -1;

    if (entry.is_pinned) {
      const pin = document.createElement("span");
      pin.className = "pin-badge";
      pin.setAttribute("role", "img");
      pin.setAttribute("aria-label", "ピン留め済み");
      pin.title = "ピン留め済み";
      pin.appendChild(createPinIcon());
      li.appendChild(pin);
    }

    const text = document.createElement("span");
    text.className = "entry-text";
    text.textContent = formatEntryPreview(entry.content);
    text.title = formatEntryPreview(entry.content, 500);
    li.appendChild(text);

    const deleteBtn = document.createElement("button");
    deleteBtn.type = "button";
    deleteBtn.className = "delete-button";
    deleteBtn.textContent = "×";
    deleteBtn.setAttribute("aria-label", "この履歴を削除");
    deleteBtn.addEventListener("click", (event) => {
      event.stopPropagation();
      void handleDeleteAt(index);
    });
    li.appendChild(deleteBtn);

    li.addEventListener("click", () => {
      selectedIndex = index;
      void handleConfirmSelected();
    });

    li.addEventListener("focus", () => {
      if (selectedIndex !== index) {
        selectedIndex = index;
        updateSelectionStyles();
      }
    });

    historyList.appendChild(li);

    if (focusSelectedItem && index === selectedIndex) {
      elementToFocus = li;
    }
  });

  updateActiveDescendant();

  const selectedEl = elementToFocus ?? getSelectedItemElement();
  if (selectedEl) {
    selectedEl.scrollIntoView({ block: "nearest" });
    if (focusSelectedItem) {
      selectedEl.focus();
    }
  }
}

function getSelectedItemElement(): HTMLLIElement | null {
  if (selectedIndex < 0 || selectedIndex >= entries.length) {
    return null;
  }
  const id = `history-item-${entries[selectedIndex].id}`;
  const el = document.getElementById(id);
  return el instanceof HTMLLIElement ? el : null;
}

function updateSelectionStyles(): void {
  const items = historyList.querySelectorAll<HTMLLIElement>(".history-item");
  items.forEach((item, idx) => {
    const isSelected = idx === selectedIndex;
    item.setAttribute("aria-selected", isSelected ? "true" : "false");
    item.tabIndex = isSelected ? 0 : -1;
  });
  updateActiveDescendant();
}

async function handleConfirmSelected(): Promise<void> {
  if (selectedIndex < 0 || selectedIndex >= entries.length) {
    return;
  }
  const target = entries[selectedIndex];
  try {
    await selectAndCopyEntry(target.id);
  } catch (err) {
    setStatusMessage(`コピーに失敗: ${String(err)}`);
  }
}

async function handleTogglePinSelected(): Promise<void> {
  if (selectedIndex < 0 || selectedIndex >= entries.length) {
    return;
  }
  const target = entries[selectedIndex];
  try {
    await togglePinEntry(target.id);
    await refreshHistory(target.id);
    getSelectedItemElement()?.focus();
  } catch (err) {
    setStatusMessage(`ピン留め更新に失敗: ${String(err)}`);
  }
}

async function handleDeleteAt(index: number): Promise<void> {
  if (index < 0 || index >= entries.length) {
    return;
  }
  const target = entries[index];
  try {
    await deleteHistoryEntry(target.id);
    const keepFocusInList = getCurrentFocusZone() === "list";
    const newEntries = entries.filter((_, i) => i !== index);
    entries = newEntries;
    selectedIndex = computeIndexAfterDelete(selectedIndex, index, newEntries.length);
    renderList(keepFocusInList && newEntries.length > 0);
    if (newEntries.length === 0) {
      searchInput.focus();
    }
  } catch (err) {
    setStatusMessage(`削除に失敗: ${String(err)}`);
  }
}

async function handleClose(): Promise<void> {
  try {
    await hidePopup();
  } catch (err) {
    setStatusMessage(`非表示処理に失敗: ${String(err)}`);
  }
}

function handleGlobalKeyDown(event: KeyboardEvent): void {
  const focusZone = getCurrentFocusZone();
  const action = resolveKeyAction({
    key: event.key,
    isComposing: isImeComposingEvent(event),
    focusZone,
    hasSelection: selectedIndex >= 0 && selectedIndex < entries.length,
    listLength: entries.length,
  });

  if (action === "noop") {
    return;
  }

  event.preventDefault();

  switch (action) {
    case "close":
      void handleClose();
      break;
    case "move_down": {
      if (focusZone === "search") {
        if (selectedIndex < 0) {
          selectedIndex = 0;
        }
        updateSelectionStyles();
        getSelectedItemElement()?.focus();
      } else {
        selectedIndex = computeNextIndex(selectedIndex, 1, entries.length);
        updateSelectionStyles();
        const el = getSelectedItemElement();
        el?.scrollIntoView({ block: "nearest" });
        el?.focus();
      }
      break;
    }
    case "move_up": {
      if (focusZone === "list" && selectedIndex === 0) {
        searchInput.focus();
      } else {
        selectedIndex = computeNextIndex(selectedIndex, -1, entries.length);
        updateSelectionStyles();
        const el = getSelectedItemElement();
        el?.scrollIntoView({ block: "nearest" });
        el?.focus();
      }
      break;
    }
    case "select_confirm":
      void handleConfirmSelected();
      break;
    case "toggle_pin":
      void handleTogglePinSelected();
      break;
    case "delete_item":
      void handleDeleteAt(selectedIndex);
      break;
  }
}

async function handlePopupOpened(): Promise<void> {
  await refreshConfig();
  searchInput.value = "";
  await refreshHistory();
  searchInput.focus();
}

async function bootstrap(): Promise<void> {
  searchInput.addEventListener("input", () => {
    void refreshHistory();
  });
  document.addEventListener("keydown", handleGlobalKeyDown);

  // バックエンド側（Focused(false)）に加え、WebView の blur でも非表示にする
  window.addEventListener("blur", () => {
    void handleClose();
  });

  await listen("popup-opened", () => {
    void handlePopupOpened();
  });
  await listen("config-updated", () => {
    void refreshConfig();
  });
  await listen("history-cleared", () => {
    void refreshHistory();
  });

  await refreshConfig();
  await refreshHistory();
  searchInput.focus();
}

void bootstrap();
