import { commands, type PetActions, type PetAnimation, type PetProject } from "../bindings";
import { getStoredItem, registerStorageValidator, setStoredItem } from "./user-storage";

export const PET_WIDTH = 64;
export const PET_HEIGHT = 32;
export const PET_FRAME_BYTES = 256;
export const PET_MAX_FRAMES = 24;
export const PET_ACTIONS = ["idle", "blink", "happy", "eat", "sleep", "surprised", "sad", "dance"] as const;
export type PetAction = typeof PET_ACTIONS[number];
export type PetStyle = 0 | 1 | 2 | 3 | 4;
export type { PetActions, PetAnimation, PetProject };

export const PET_ACTION_LABELS: Record<PetAction, string> = {
  idle: "待机", blink: "眨眼", happy: "开心", eat: "吃东西", sleep: "睡觉", surprised: "惊讶", sad: "委屈", dance: "跳舞",
};
export const PET_PRESETS: { style: PetStyle; name: string; title: string; description: string; color: string }[] = [
  { style: 0, name: "Orbit", title: "灵动双眼", description: "好奇地张望，笑成两道月牙。", color: "#8b81e3" },
  { style: 1, name: "Mochi", title: "团子猫", description: "尖耳朵、小胡须，开心时摇尾巴。", color: "#d99a62" },
  { style: 2, name: "Bunbun", title: "长耳兔", description: "竖起耳朵听你说话，蹦跳着打招呼。", color: "#d989a7" },
  { style: 3, name: "Pudding", title: "布丁史莱姆", description: "软乎乎的小团子，吃饱了就打瞌睡。", color: "#68aa96" },
];

export const blankPetFrame = (): string => "00".repeat(PET_FRAME_BYTES);
export function petFrameBytes(frame: string): Uint8Array {
  if (!/^[0-9a-fA-F]{512}$/.test(frame)) throw new Error("像素帧必须包含 256 个字节。");
  return Uint8Array.from({ length: PET_FRAME_BYTES }, (_, index) => Number.parseInt(frame.slice(index * 2, index * 2 + 2), 16));
}
export const petFrameHex = (bytes: Uint8Array): string => Array.from(bytes, (value) => value.toString(16).padStart(2, "0")).join("");
export const petFrameCount = (project: PetProject): number => PET_ACTIONS.reduce((total, action) => total + project.actions[action].frames.length, 0);
export function pixelOn(bytes: Uint8Array, x: number, y: number): boolean {
  return ((bytes[y * 8 + (x >> 3)] ?? 0) & (0x80 >> (x & 7))) !== 0;
}
export function setPetPixel(bytes: Uint8Array, x: number, y: number, on: boolean): void {
  if (x < 0 || x >= PET_WIDTH || y < 0 || y >= PET_HEIGHT) return;
  const offset = y * 8 + (x >> 3);
  const mask = 0x80 >> (x & 7);
  bytes[offset] = on ? (bytes[offset] ?? 0) | mask : (bytes[offset] ?? 0) & ~mask;
}

export function newPetProject(): PetProject {
  return {
    format: "wl1-pet-v1", name: "MyPet", width: PET_WIDTH, height: PET_HEIGHT,
    actions: Object.fromEntries(PET_ACTIONS.map((action) => [action, { interval: 250, frames: action === "idle" ? [blankPetFrame()] : [] }])) as PetActions,
  };
}

/** Synchronous structural guard used by localStorage draft validation; authoritative encoding/validation lives in Rust. */
export function validatePetProject(value: unknown): PetProject {
  if (!value || typeof value !== "object") throw new Error("桌宠工程格式无效。");
  const project = value as Partial<PetProject>;
  if (project.format !== "wl1-pet-v1" || project.width !== 64 || project.height !== 32) throw new Error("请导入 64 × 32 的 wl1-pet-v1 工程。");
  if (typeof project.name !== "string" || !/^[\x20-\x7e]{1,16}$/.test(project.name) || !project.name.trim()) throw new Error("宠物名称需要 1–16 个英文、数字或 ASCII 符号。");
  if (!project.actions || typeof project.actions !== "object") throw new Error("工程缺少动作数据。");
  const actions = {} as PetActions;
  for (const action of PET_ACTIONS) {
    const animation = project.actions[action];
    if (!animation || !Array.isArray(animation.frames) || animation.frames.length > 4 || !Number.isInteger(animation.interval) || animation.interval < 80 || animation.interval > 1000) {
      throw new Error(`${PET_ACTION_LABELS[action]}需要 0–4 帧，帧间隔须为 80–1000 ms。`);
    }
    if (action === "idle" && !animation.frames.length) throw new Error("待机动作至少需要 1 帧。");
    actions[action] = { interval: animation.interval, frames: animation.frames.map((frame: unknown) => {
      if (typeof frame !== "string" || !/^[0-9a-fA-F]{512}$/.test(frame)) throw new Error("像素帧数据无效，必须为 256 字节十六进制。");
      return frame.toLowerCase();
    }) };
  }
  const result: PetProject = { format: "wl1-pet-v1", name: project.name, width: 64, height: 32, actions };
  if (petFrameCount(result) > PET_MAX_FRAMES) throw new Error("全部动作合计最多 24 帧。");
  return result;
}

export function fetchPetPreset(style: PetStyle): Promise<PetProject> {
  return commands.petPreset(style);
}

export function validatePetProjectRemote(value: unknown): Promise<PetProject> {
  return commands.petValidateProject(value);
}

export async function encodePetPackage(input: PetProject): Promise<Uint8Array> {
  const bytes = await commands.petEncodePackage(input);
  return Uint8Array.from(bytes);
}

const STORAGE_KEY = "studio.esp-c3.pet.v1";
export function loadStoredPetProject(): PetProject | null {
  try { const raw = getStoredItem(STORAGE_KEY); if (raw) return validatePetProject(JSON.parse(raw)); } catch { /* An invalid draft never prevents opening the editor. */ }
  return null;
}
export async function savePetProject(project: PetProject): Promise<boolean> {
  try { const valid = validatePetProject(project); return await setStoredItem(STORAGE_KEY, JSON.stringify(valid)); } catch { return false; }
}

registerStorageValidator(STORAGE_KEY, validatePetProject);
