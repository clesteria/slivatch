import { describe, expect, it } from "vitest";
import {
  computeIndexAfterDelete,
  computeNextIndex,
  formatEntryPreview,
  isImeComposingEvent,
  resolveKeyAction,
} from "./history";

describe("isImeComposingEvent", () => {
  it("isComposing / Process / keyCode 229 を IME 変換中として判定する", () => {
    expect(isImeComposingEvent({ isComposing: true, key: "Enter", keyCode: 13 })).toBe(true);
    expect(isImeComposingEvent({ isComposing: false, key: "Process", keyCode: 229 })).toBe(true);
    expect(isImeComposingEvent({ isComposing: false, key: "Enter", keyCode: 229 })).toBe(true);
    expect(isImeComposingEvent({ isComposing: false, key: "Enter", keyCode: 13 })).toBe(false);
    expect(isImeComposingEvent({ isComposing: false, key: "Escape", keyCode: 27 })).toBe(false);
  });
});

describe("resolveKeyAction", () => {
  it("IME 変換中は制御キーを発火させない", () => {
    for (const key of ["Enter", "Escape", "ArrowUp", "ArrowDown", "p", "Delete"]) {
      expect(
        resolveKeyAction({
          key,
          isComposing: true,
          focusZone: "list",
          hasSelection: true,
          listLength: 5,
        }),
      ).toBe("noop");
    }
  });

  it("検索入力欄フォーカス時は p と Delete を通常入力扱いとする", () => {
    expect(
      resolveKeyAction({
        key: "p",
        isComposing: false,
        focusZone: "search",
        hasSelection: true,
        listLength: 3,
      }),
    ).toBe("noop");

    expect(
      resolveKeyAction({
        key: "Delete",
        isComposing: false,
        focusZone: "search",
        hasSelection: true,
        listLength: 3,
      }),
    ).toBe("noop");
  });

  it("リストフォーカス時は p でピン留め、Delete で削除を返す", () => {
    expect(
      resolveKeyAction({
        key: "p",
        isComposing: false,
        focusZone: "list",
        hasSelection: true,
        listLength: 3,
      }),
    ).toBe("toggle_pin");

    expect(
      resolveKeyAction({
        key: "Delete",
        isComposing: false,
        focusZone: "list",
        hasSelection: true,
        listLength: 3,
      }),
    ).toBe("delete_item");
  });

  it("選択項目がない場合は Enter / p / Delete を無視する", () => {
    for (const key of ["Enter", "p", "Delete"]) {
      expect(
        resolveKeyAction({
          key,
          isComposing: false,
          focusZone: "list",
          hasSelection: false,
          listLength: 0,
        }),
      ).toBe("noop");
    }
  });

  it("Escape は常に close を返す", () => {
    expect(
      resolveKeyAction({
        key: "Escape",
        isComposing: false,
        focusZone: "search",
        hasSelection: false,
        listLength: 0,
      }),
    ).toBe("close");
  });
});

describe("computeNextIndex", () => {
  it("範囲内でクランプする", () => {
    expect(computeNextIndex(0, -1, 3)).toBe(0);
    expect(computeNextIndex(2, 1, 3)).toBe(2);
    expect(computeNextIndex(0, 1, 3)).toBe(1);
    expect(computeNextIndex(-1, 1, 3)).toBe(0);
    expect(computeNextIndex(0, 1, 0)).toBe(-1);
  });
});

describe("computeIndexAfterDelete", () => {
  it("削除位置に応じて選択位置を調整する", () => {
    expect(computeIndexAfterDelete(2, 0, 2)).toBe(1);
    expect(computeIndexAfterDelete(2, 2, 2)).toBe(1);
    expect(computeIndexAfterDelete(0, 0, 0)).toBe(-1);
    expect(computeIndexAfterDelete(0, 0, 2)).toBe(0);
  });
});

describe("formatEntryPreview", () => {
  it("改行や連続空白を 1 行に整形して切り詰める", () => {
    expect(formatEntryPreview("hello\n\t  world")).toBe("hello world");
    expect(formatEntryPreview("abcdef", 4)).toBe("abcd…");
  });
});
