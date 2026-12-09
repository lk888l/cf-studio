import {
  commands,
  type FirmwareLegTravel,
  type LegGeometry,
  type LegKinematicsProfile_Serialize,
  type LegPose,
  type Point2D,
  type TrajectoryPoint,
} from "../bindings";

export type { FirmwareLegTravel, LegGeometry, LegPose, Point2D, TrajectoryPoint };
export type LegKinematicsProfile = LegKinematicsProfile_Serialize;

export const DEFAULT_LEG_GEOMETRY: LegGeometry = {
  driveLength: 40,
  upperLength: 40,
  couplerLength: 20,
  wheelLinkLength: 50,
  anchorX: 15,
  anchorY: -20,
  wheelRadius: 10,
};

/** Values hard-coded by car_firmware on the upstream main branch. */
export const FIRMWARE_LEG_LIMITS = {
  solverThetaMin: 0,
  solverThetaMax: 80,
  targetHeightMin: 44.5,
  targetHeightMax: 78.5,
  servoAngleMin: 0,
  servoAngleMax: 50,
  servoAngleOffset: 10,
} as const;

export function computeLegProfile(geometry: LegGeometry): Promise<LegKinematicsProfile> {
  return commands.legKinematicsProfile(geometry);
}

export function solveLegKinematics(geometry: LegGeometry, theta: number): Promise<LegPose | null> {
  return commands.legKinematicsSolve(geometry, theta);
}

export function firmwareServoAngle(theta: number): number {
  const requested = theta - FIRMWARE_LEG_LIMITS.servoAngleOffset;
  return Math.min(FIRMWARE_LEG_LIMITS.servoAngleMax, Math.max(FIRMWARE_LEG_LIMITS.servoAngleMin, requested));
}

export function trajectoryPolyline(points: TrajectoryPoint[]): string {
  return points.map((point) => `${point.x.toFixed(2)},${point.y.toFixed(2)}`).join(" ");
}
