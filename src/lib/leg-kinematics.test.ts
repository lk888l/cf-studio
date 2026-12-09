import { beforeEach, describe, expect, it, vi } from "vitest";

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import {
  DEFAULT_LEG_GEOMETRY,
  computeLegProfile,
  firmwareServoAngle,
  solveLegKinematics,
  trajectoryPolyline,
} from "./leg-kinematics";

beforeEach(() => {
  vi.clearAllMocks();
});

describe("腿部运动学", () => {
  it("格式化轨迹折线并按固件限幅换算舵机命令角", () => {
    expect(trajectoryPolyline([
      { theta: 12, x: 1.234, y: 45.678 },
      { theta: 24, x: -3.5, y: 60 },
    ])).toBe("1.23,45.68 -3.50,60.00");
    expect(firmwareServoAngle(11.189)).toBeCloseTo(1.189, 3);
    expect(firmwareServoAngle(0)).toBe(0);
    expect(firmwareServoAngle(80)).toBe(50);
  });

  it("将曲线剖面与单点求解委托给 Rust 命令", async () => {
    const profile = {
      firmwareTravel: { minimumTheta: 11.189, maximumTheta: 60, minimumHeight: 44.5, maximumHeight: 78.293 },
      thetaMin: 11.2,
      thetaMax: 60,
      solverTrajectory: [],
      trajectory: [],
      solverTraceSegments: [],
      traceSegments: [],
      mechanismEnvelope: [],
    };
    invoke.mockResolvedValueOnce(profile);
    await expect(computeLegProfile(DEFAULT_LEG_GEOMETRY)).resolves.toEqual(profile);
    expect(invoke).toHaveBeenCalledWith("leg_kinematics_profile", { geometry: DEFAULT_LEG_GEOMETRY }, undefined);

    invoke.mockResolvedValueOnce(null);
    await expect(solveLegKinematics(DEFAULT_LEG_GEOMETRY, 45)).resolves.toBeNull();
    expect(invoke).toHaveBeenCalledWith("leg_kinematics_solve", { geometry: DEFAULT_LEG_GEOMETRY, theta: 45 }, undefined);
  });
});
