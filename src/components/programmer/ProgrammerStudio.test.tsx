import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { ProgrammerStudio } from "./ProgrammerStudio";

describe("单片机烧录器入口", () => {
  it("独立应用直接显示通用 STM32 工具，不显示产品导航或无线探针", () => {
    const html = renderToStaticMarkup(<ProgrammerStudio />);
    expect(html).toContain("单片机烧录器");
    expect(html).toContain("USB ST-Link");
    expect(html).toContain("目标芯片（自动识别）");
    expect(html).toContain("BIN / Intel HEX / ELF / AXF");
    expect(html).toContain("通用模式可写入整个主 Flash");
    expect(html).not.toMatch(/返回产品库|StickS3|Wi-Fi|CMSIS-DAP|STM32F411CEU|STM32F103C8T6/);
  });

  it("产品库入口提供返回键，浏览器预览禁用文件选择和真机操作", () => {
    const html = renderToStaticMarkup(<ProgrammerStudio onBack={() => undefined} />);
    expect(html).toContain("返回产品库");
    expect(html).toContain("当前为浏览器预览");
    expect(html).toMatch(/<input [^>]*type="file"[^>]*disabled/);
    const buttons = html.match(/<button\b[^>]*>[\s\S]*?<\/button>/g) ?? [];
    for (const label of ["连接并识别", "复位运行", "烧录固件", "仅校验文件与 Flash", "读取全部 Flash", "擦除全部 Flash"]) {
      expect(buttons.find((button) => button.includes(label))).toContain("disabled");
    }
  });
});
