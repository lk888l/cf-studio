import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { createElement } from "react";
import v21 from "./__fixtures__/knob-v21-status.json";
import { KnobReferenceEditor, replaceKnobReferenceDraft, knobReferenceApplyBlocked } from "../components/knob/KnobStudio";
import { knobReferenceChanged, validateKnobReferenceConfig, type KnobTelemetry } from "./knob";

// Synthetic v2 capability variations; wire parsing and payload diffing are covered in Rust smartknob-core.
function modern(): KnobTelemetry {
  const sample = structuredClone(v21) as KnobTelemetry;
  sample.reference_config_version = 2; sample.reference_current_limit = 4.5; sample.state = "idle";
  for (const entry of Object.values(sample.config.reference_modes!)) {
    entry.strength = 20; entry.damping = 0.003; entry.endstop = 8; entry.scale = 1;
    entry.endstop_damping = 0.04; entry.click_enabled = false; entry.click = 0.08;
  }
  return sample;
}

describe("Independent detent v2 UI & validation contract", () => {
  it("uses version-specific strength and damping bounds", () => {
    const entry = modern().config.reference_modes!["12"]!;
    expect(validateKnobReferenceConfig({ ...entry, strength: 1000, damping: 0.5 }, 12, 2)).toBeNull();
    expect(validateKnobReferenceConfig({ ...entry, strength: 1000.1 }, 12, 2)).not.toBeNull();
    expect(validateKnobReferenceConfig({ ...entry, damping: 0.501 }, 12, 2)).not.toBeNull();
    expect(validateKnobReferenceConfig({ ...entry, strength: 101 }, 12, 1)).not.toBeNull();
    expect(validateKnobReferenceConfig({ ...entry, strength: 20, damping: 5 }, 12, 1)).toBeNull();
  });

  it("detects click-only or endpoint-only edits and blocks running application on legacy firmware", () => {
    const sample = modern(); const draft = structuredClone(sample.config);
    draft.reference_modes!["12"]!.click_enabled = true;
    expect(knobReferenceChanged(draft, sample.config)).toBe(true);
    expect(knobReferenceApplyBlocked(draft, sample.config, "active")).toBe(true);
  });

  it("restores all editable v2 fields only into the selected local draft", () => {
    const sample = modern(); const before = structuredClone(sample.config);
    const defaults = { ...sample.config.reference_modes!["12"]!, click_enabled: true, endstop_damping: 0.1, strength: 30 };
    const draft = replaceKnobReferenceDraft(sample.config, 12, defaults);
    expect(draft.reference_modes!["12"]).toEqual(defaults);
    expect(draft.reference_modes!["11"]).toEqual(before.reference_modes!["11"]);
    expect(sample.config).toEqual(before);
  });

  it("renders physical units, independent endpoint damping and an optional click toggle", () => {
    const props = { mode: 12, version: 2, config: modern().config.reference_modes!["12"]!, disabled: false, canRestore: true, currentLimit: 4.5, onChange: () => undefined, onRestore: () => undefined };
    const html = renderToStaticMarkup(createElement(KnobReferenceEditor, props));
    expect(html).toContain("档位力度"); expect(html).toContain("端点阻尼"); expect(html).toContain("A/rad");
    expect(html).toContain('aria-label="启用切档点击"');
    expect(html).toMatch(/aria-label="点击脉冲电流"[^>]*disabled/);
    const enabled = renderToStaticMarkup(createElement(KnobReferenceEditor, { ...props, config: { ...props.config, click_enabled: true } }));
    expect(enabled).not.toMatch(/aria-label="点击脉冲电流"[^>]*disabled/);
    const old = renderToStaticMarkup(createElement(KnobReferenceEditor, { ...props, version: 1, config: v21.config.reference_modes["12"] }));
    expect(old).not.toContain('aria-label="启用切档点击"'); expect(old).toContain("旧版参考算法");
  });
});
