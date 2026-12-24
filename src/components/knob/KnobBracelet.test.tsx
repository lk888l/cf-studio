import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { DEFAULT_BRACELET_APPEARANCE, DEFAULT_WOOD_COLOR } from "../../lib/knob-bracelet";
import { jadeBeadPalettes, woodBeadPalettes } from "./bracelet-scene";
import { KnobBracelet, KnobBraceletStylePanel } from "./KnobBracelet";

describe("KnobBracelet window UI", () => {
  it("renders the resizable normal mode with appearance and desktop pet triggers", () => {
    const html = renderToStaticMarkup(<KnobBracelet channelId={null} />);
    expect(html).toContain("电子手串");
    expect(html).toContain('aria-label="修改手串材质与颜色"');
    expect(html).toContain("外观");
    expect(html).toContain('data-material="jade"');
    expect(html).toContain('aria-label="开启桌宠模式"');
    expect(html).toContain("桌宠");
    expect(html).toContain("本次拨珠");
    expect(html).toContain('aria-expanded="false"');
    expect(html).not.toContain("bracelet-pet-hud");
    expect(html).not.toContain('id="bracelet-style-panel"');
  });

  it("renders color and material controls for both jade and wood modes", () => {
    const noop = () => undefined;
    const jadeHtml = renderToStaticMarkup(<KnobBraceletStylePanel
      appearance={DEFAULT_BRACELET_APPEARANCE}
      onSelectMaterial={noop}
      onSelectColor={noop}
      onReset={noop}
      onClose={noop}
    />);
    expect(jadeHtml).toContain("材质与颜色");
    expect(jadeHtml).toContain("温润玉石");
    expect(jadeHtml).toContain("翡翠绿");
    expect(jadeHtml).toContain('type="color"');
    expect(jadeHtml).toContain("#168975");
    expect(jadeHtml).toContain("disabled");

    const woodHtml = renderToStaticMarkup(<KnobBraceletStylePanel
      appearance={{ material: "wood", color: DEFAULT_WOOD_COLOR }}
      onSelectMaterial={noop}
      onSelectColor={noop}
      onReset={noop}
      onClose={noop}
    />);
    expect(woodHtml).toContain("天然木纹");
    expect(woodHtml).toContain("小叶紫檀");
    expect(woodHtml).toContain("黄花梨");
    expect(woodHtml).toContain("老山檀香");
    expect(woodHtml).toContain("沉香木");
    expect(woodHtml).toContain("金丝楠木");
    expect(woodHtml).toContain("乌木黑檀");
    expect(woodHtml).toContain(DEFAULT_WOOD_COLOR.toUpperCase());

    const customHtml = renderToStaticMarkup(<KnobBraceletStylePanel
      appearance={{ material: "wood", color: "#4a6b5d" }}
      onSelectMaterial={noop}
      onSelectColor={noop}
      onReset={noop}
      onClose={noop}
    />);
    expect(customHtml).toContain("自定义");
    expect(customHtml).toContain("#4A6B5D");
  });

  it("derives valid 5-stop shading ramps for jade and wood materials", () => {
    const classic = jadeBeadPalettes("#168975");
    expect(classic.primary).toEqual(["#c2f7d9", "#63cba9", "#168975", "#074d4a", "#062a31"]);
    expect(classic.main[2]).toBe("#c67020");

    const amberJade = jadeBeadPalettes("#c67020");
    expect(amberJade.main[2]).toBe("#168975");

    for (const hex of ["#000000", "#ffffff", "#822d24", "#ab5f2b", "#3b3330"]) {
      const jadeSet = jadeBeadPalettes(hex);
      const woodSet = woodBeadPalettes(hex);
      expect(jadeSet.primary).toHaveLength(5);
      expect(woodSet.primary).toHaveLength(5);
      for (const stop of [...jadeSet.primary, ...jadeSet.secondary, ...woodSet.primary, ...woodSet.secondary]) {
        expect(stop).toMatch(/^#[0-9a-f]{6}$/);
      }
      expect(woodSet.grain.darkGrain).toMatch(/^#[0-9a-f]{8}$/);
      expect(woodSet.grain.lightGrain).toMatch(/^#[0-9a-f]{8}$/);
      expect(woodSet.grain.pore).toMatch(/^#[0-9a-f]{8}$/);
    }
    // Golden wood pairs with turquoise Guru bead for authentic contrast.
    expect(woodBeadPalettes("#ab5f2b").main[2]).toBe("#1f9490");
  });
});
