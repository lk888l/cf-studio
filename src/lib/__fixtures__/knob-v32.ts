import type { KnobTelemetry } from "../knob";
import status from "./knob-v32-status.json";

function pair(values: number[]): [number, number] {
  const [forward, reverse] = values;
  if (values.length !== 2 || forward === undefined || reverse === undefined) throw new Error("Expected both scan directions");
  return [forward, reverse];
}

export function knobV32Snapshot(): KnobTelemetry {
  const sample = structuredClone(status);
  sample.config.sense_gain = 0.15; // Normalized by smartknob-core.
  return {
    ...sample,
    cogging: {
      ...sample.cogging,
      speed_rms_off: pair(sample.cogging.speed_rms_off),
      speed_rms_on: pair(sample.cogging.speed_rms_on),
    },
  } as KnobTelemetry;
}
