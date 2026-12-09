import { beforeEach, describe, expect, it, vi } from "vitest";

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { parseCardDump, type CardDump } from "./nfc";
import { compareCardDumps, comparisonReducer, emptyComparisonWorkspace } from "./nfc-comparison";

function classic(kind: "classic1k" | "classic4k" = "classic1k"): CardDump {
  const sectorCount = kind === "classic1k" ? 16 : 40;
  const units = kind === "classic1k" ? 64 : 256;
  return {
    uid: "11223344", atqa: "0400", sak: kind === "classic1k" ? 8 : 24, kind,
    label: kind, unitSize: 16, readAt: 1000, durationMs: 10, unresolvedSectors: 0, warnings: [],
    units: Array.from({ length: units }, (_, index) => ({
      index, sector: index < 128 ? Math.floor(index / 4) : 32 + Math.floor((index - 128) / 16),
      isManufacturer: index === 0, isTrailer: index < 128 ? index % 4 === 3 : index % 16 === 15,
      data: (index < 128 ? index % 4 === 3 : index % 16 === 15) ? "000000000000FF078000000000000000" : "00".repeat(16),
    })),
    sectors: Array.from({ length: sectorCount }, (_, index) => {
      const firstBlock = index < 32 ? index * 4 : 128 + (index - 32) * 16;
      const blockCount = index < 32 ? 4 : 16;
      return { index, firstBlock, blockCount, trailerBlock: firstBlock + blockCount - 1,
        keyA: "A0A1A2A3A4A5", keyB: "FFFFFFFFFFFF", keySource: "dictionary", resolved: true };
    }),
  };
}

function changeByte(dump: CardDump, index: number, offset: number, byte: string) {
  const unit = dump.units.find((unit) => unit.index === index);
  if (!unit?.data) throw new Error("missing test unit");
  unit.data = unit.data.slice(0, offset * 2) + byte + unit.data.slice(offset * 2 + 2);
}

beforeEach(() => {
  vi.clearAllMocks();
});

describe("NFC read-back comparison delegation", () => {
  it("delegates dump comparison to Rust nfc_compare_dumps", async () => {
    const a = classic();
    const b = classic();
    const response = {
      compatible: true,
      metadata: [],
      units: [],
      keys: [],
      equalUnits: 64,
      differentUnits: 0,
      incompleteUnits: 0,
      differentBytes: 0,
      status: "equal" as const,
    };
    invoke.mockResolvedValueOnce(response);
    await expect(compareCardDumps(a, b)).resolves.toEqual(response);
    expect(invoke).toHaveBeenCalledWith("nfc_compare_dumps", { a, b }, undefined);
  });
});

describe("NFC comparison workspace workflow", () => {
  it("adds successive reads as independent A/B snapshots even for the same UID", () => {
    const source = classic();
    const first = comparisonReducer(emptyComparisonWorkspace(), { type: "add", entries: [{ dump: source, source: "读卡结果" }] });
    changeByte(source, 1, 0, "AB");
    source.sectors[0]!.keyA = "112233445566";
    source.warnings.push("later warning");
    const second = comparisonReducer(first, { type: "add", entries: [{ dump: source, source: "读卡结果" }] });
    expect([second.a, second.b]).toEqual([1, 2]);
    expect(second.entries[0]?.dump.units[1]?.data).toBe("00".repeat(16));
    expect(second.entries[0]?.dump.sectors[0]?.keyA).toBe("A0A1A2A3A4A5");
    expect(second.entries[0]?.dump.warnings).toEqual([]);
    expect(second.entries[1]?.dump.units[1]?.data).toBe(`AB${"00".repeat(15)}`);
    expect(source).not.toBe(second.entries[1]?.dump);
  });

  it("imports two JSON snapshots together, then preserves A/B when a third snapshot is added", () => {
    const entries = ["first.json", "second.json"].map((name) => ({ dump: parseCardDump(JSON.stringify(classic())), name, source: "JSON 文件" }));
    const first = comparisonReducer(emptyComparisonWorkspace(), { type: "add", entries });
    const second = comparisonReducer(first, { type: "add", entries: [{ dump: classic(), source: "读卡结果" }] });
    expect([second.a, second.b]).toEqual([1, 2]);
    expect(second.entries.map((entry) => entry.name)).toEqual(["first.json", "second.json", "卡片记录 3"]);
  });

  it("swaps selections and cannot compare an entry to itself", () => {
    const state = comparisonReducer(emptyComparisonWorkspace(), { type: "add", entries: [1, 2].map(() => ({ dump: classic(), source: "读卡结果" })) });
    const selected = comparisonReducer(state, { type: "select", side: "a", id: 2 });
    expect([selected.a, selected.b]).toEqual([2, 1]);
    expect(comparisonReducer(selected, { type: "swap" })).toEqual(state);
    expect(comparisonReducer(state, { type: "select", side: "b", id: 999 })).toBe(state);
  });

  it("clears removed selections instead of leaving a stale comparison and fills the vacant side next", () => {
    const state = comparisonReducer(emptyComparisonWorkspace(), { type: "add", entries: [1, 2].map(() => ({ dump: classic(), source: "读卡结果" })) });
    const removed = comparisonReducer(state, { type: "remove", id: 1 });
    expect(removed.a).toBeNull();
    expect(removed.b).toBe(2);
    expect(removed.entries).toHaveLength(1);
    const next = comparisonReducer(removed, { type: "add", entries: [{ dump: classic(), source: "读卡结果" }] });
    expect([next.a, next.b]).toEqual([3, 2]);
    const cleared = comparisonReducer(next, { type: "clear" });
    expect(cleared.entries).toEqual([]);
    expect([cleared.a, cleared.b]).toEqual([null, null]);
    expect(cleared.nextId).toBe(4);
  });
});
