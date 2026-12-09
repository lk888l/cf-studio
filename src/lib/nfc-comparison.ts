import {
  commands,
  type ComparedField_Serialize,
  type ComparedKeyField_Serialize,
  type ComparedUnitKind,
  type ComparedUnit_Serialize,
  type ComparisonStatus,
  type DumpComparison_Serialize,
} from "../bindings";
import type { CardDump } from "./nfc";

export type { ComparisonStatus, ComparedUnitKind };
export type ComparisonSide = "a" | "b";
export type ComparisonByte = string | null;
export type ComparedField = ComparedField_Serialize;
export type ComparedKeyField = ComparedKeyField_Serialize;
export type ComparedUnit = ComparedUnit_Serialize;
export type DumpComparison = DumpComparison_Serialize;

export interface ComparisonEntry {
  id: number;
  name: string;
  source: string;
  dump: CardDump;
}

export interface ComparisonWorkspace {
  entries: ComparisonEntry[];
  a: number | null;
  b: number | null;
  nextId: number;
}

export type ComparisonAction =
  | { type: "add"; entries: { dump: CardDump; source: string; name?: string }[] }
  | { type: "select"; side: ComparisonSide; id: number | null }
  | { type: "remove"; id: number }
  | { type: "swap" }
  | { type: "clear" };

export const emptyComparisonWorkspace = (): ComparisonWorkspace => ({ entries: [], a: null, b: null, nextId: 1 });

/** Keep independent snapshots: another read, import or source edit must not alter the baseline. */
export function comparisonReducer(state: ComparisonWorkspace, action: ComparisonAction): ComparisonWorkspace {
  switch (action.type) {
    case "add": {
      const added = action.entries.map((entry, offset) => ({
        id: state.nextId + offset,
        name: entry.name || `卡片记录 ${state.nextId + offset}`,
        source: entry.source,
        dump: structuredClone(entry.dump),
      }));
      let { a, b } = state;
      for (const entry of added) {
        if (a === null) a = entry.id;
        else if (b === null) b = entry.id;
      }
      return { entries: [...state.entries, ...added], a, b, nextId: state.nextId + added.length };
    }
    case "select": {
      if (action.id !== null && !state.entries.some((entry) => entry.id === action.id)) return state;
      const other = action.side === "a" ? "b" : "a";
      // Selecting the other side's card exchanges the two selections.
      return { ...state, [action.side]: action.id, [other]: action.id !== null && state[other] === action.id ? state[action.side] : state[other] };
    }
    case "remove":
      return { ...state, entries: state.entries.filter((entry) => entry.id !== action.id), a: state.a === action.id ? null : state.a, b: state.b === action.id ? null : state.b };
    case "swap":
      return { ...state, a: state.b, b: state.a };
    case "clear":
      return { ...state, entries: [], a: null, b: null };
  }
}

/** Compare recorded contents by address in Rust; capture time and diagnostics are not card contents. */
export function compareCardDumps(a: CardDump, b: CardDump): Promise<DumpComparison> {
  return commands.nfcCompareDumps(a, b);
}
