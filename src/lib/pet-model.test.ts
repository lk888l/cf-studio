import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import {
  blankPetFrame, encodePetPackage, fetchPetPreset, loadStoredPetProject,
  newPetProject, petFrameBytes, petFrameHex, pixelOn, savePetProject,
  setPetPixel, validatePetProject, validatePetProjectRemote,
} from "./pet-model";

beforeEach(() => vi.clearAllMocks());
afterEach(() => vi.unstubAllGlobals());

describe("桌宠画布像素与 Rust 命令委托", () => {
  it("按 row-major MSB 打包像素，不会与 OLED 的 page 格式混淆", () => {
    const bytes = new Uint8Array(256);
    setPetPixel(bytes, 0, 0, true); setPetPixel(bytes, 7, 0, true);
    setPetPixel(bytes, 63, 0, true); setPetPixel(bytes, 0, 1, true);
    setPetPixel(bytes, 63, 31, true); setPetPixel(bytes, -1, 0, true);
    expect(bytes[0]).toBe(0x81); expect(bytes[7]).toBe(0x01);
    expect(bytes[8]).toBe(0x80); expect(bytes[255]).toBe(0x01);
    expect(pixelOn(bytes, 63, 31)).toBe(true);
    setPetPixel(bytes, 7, 0, false);
    expect(bytes[0]).toBe(0x80);
    expect(petFrameBytes(petFrameHex(bytes))).toEqual(bytes);
  });

  it("预设、校验与 PET1 打包委托给 Rust 命令", async () => {
    const project = newPetProject();
    invoke.mockResolvedValueOnce(project);
    await expect(fetchPetPreset(1)).resolves.toEqual(project);
    expect(invoke).toHaveBeenCalledWith("pet_preset", { style: 1 }, undefined);

    invoke.mockResolvedValueOnce(project);
    await expect(validatePetProjectRemote(project)).resolves.toEqual(project);
    expect(invoke).toHaveBeenCalledWith("pet_validate_project", { project }, undefined);

    invoke.mockResolvedValueOnce([0x50, 0x45, 0x54, 0x31]);
    await expect(encodePetPackage(project)).resolves.toEqual(new Uint8Array([0x50, 0x45, 0x54, 0x31]));
    expect(invoke).toHaveBeenCalledWith("pet_encode_package", { project }, undefined);
  });

  it("本地草稿守卫规范化帧数据、拒绝非法输入且损坏存储返回 null", async () => {
    const original = newPetProject();
    original.actions.idle.frames = ["AA".repeat(256)];
    const valid = validatePetProject(JSON.parse(JSON.stringify(original)));
    expect(valid.actions.idle.frames[0]).toBe("aa".repeat(256));
    valid.actions.idle.frames.push(blankPetFrame());
    expect(original.actions.idle.frames).toHaveLength(1);

    const store = { getItem: vi.fn(() => "{broken"), setItem: vi.fn() };
    vi.stubGlobal("localStorage", store);
    expect(loadStoredPetProject()).toBeNull();
    expect(await savePetProject(newPetProject())).toBe(true);
    const validWrites = store.setItem.mock.calls.length;
    expect(await savePetProject({ ...newPetProject(), name: "中文" })).toBe(false);
    expect(store.setItem.mock.calls).toHaveLength(validWrites);
    store.setItem.mockImplementation(() => { throw new Error("quota"); });
    expect(await savePetProject(newPetProject())).toBe(false);
  });
});
