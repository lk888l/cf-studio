import { bundledFirmware } from "./c3-ota-desktop";
import { test, expect } from "vitest";
import { imageVersion, checkHost, maxImageSize, newerFirmware, uploadFirmware, waitForBoot, type OtaRequest } from "./c3-ota";
function fixture() {
  const data = new Uint8Array(20480);
  data[0] = 0xe9;
  data[12] = 5;
  new DataView(data.buffer).setUint32(32, 0xabcd5432, true);
  data.set(new TextEncoder().encode("2.0.1"), 48);
  data.set(new TextEncoder().encode("espc3_integrated"), 80);
  data[data.length - 4096] = 0xe7;
  data[data.length - 4095] = 2;
  return data;
}
test("拒绝异型、无签名应用与非法主机地址", () => {
  const bytes = fixture();
  expect(imageVersion(bytes)).toBe("2.0.1");
  bytes[12] = 0;
  expect(() => imageVersion(bytes)).toThrow();
  expect(() => imageVersion(fixture().slice(0, -4096))).toThrow();
  expect(() => checkHost("192.168.1.2:8000")).toThrow();
});

test("使用实际 OTA 槽容量和设备相同的递增版本规则", () => {
  expect(maxImageSize).toBe(0x1f0000);
  expect(newerFirmware("1.10.0", "1.9.99")).toBe(true);
  for (const v of ["1.3.3", "1.2.10", "1.3", "1.03.4", "4294967296.0.0"])
    expect(newerFirmware(v, "1.3.3")).toBe(false);
});
test("设备确认每一块的偏移，重启后校验运行版本与任务编号", async () => {
  const b = fixture();
  let n = 0;
  const req: OtaRequest = async (path, token, body) => {
    if (path === "session") {
      expect(body).toEqual({ code: "000123" });
      return { token: "b".repeat(32) };
    }
    if (path === "status")
      return {
        job: 5,
        size: b.length,
        received: n,
        state: "confirmed",
        version: "2.0.1",
        running: "2.0.1",
        slot: "ota_1",
        error: "",
        busy: false,
        https_configured: false,
      };
    expect(token).toBe("b".repeat(32));
    if (path === "begin") return { job: 5 };
    if (path === "finish?job=5") return { accepted: true };
    expect(path).toBe("chunk?job=5&offset=" + n);
    n += (body as ArrayBuffer).byteLength;
    return { received: n };
  };
  const job = await uploadFirmware(
    req,
    "000123",
    b.buffer,
    { version: "2.0.1", size: b.length, sha256: "a".repeat(64) },
    () => {},
    () => false,
  );
  expect(
    (
      await waitForBoot(
        req,
        "2.0.1",
        job,
        () => true,
        () => {},
      )
    ).running,
  ).toBe("2.0.1");
});

test("发布内置应用能从 Vite 资产还原且与签名发布清单一致", async () => {
  const firmware = await bundledFirmware();
  expect(imageVersion(new Uint8Array(firmware.bytes))).toBe(firmware.info.version);
  expect(firmware.info.sha256).toMatch(/^[0-9a-f]{64}$/);
  expect(firmware.info.size).toBe(firmware.bytes.byteLength);
});
