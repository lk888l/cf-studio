//! Five-bar leg forward/inverse kinematics and firmware travel bounds.
//!
//! Coordinates intentionally use positive Y down, matching both the original
//! inverted Matplotlib axis (`simulation/Leg_kinematics.py`) and SVG rendering.

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::bindings::JsF64;

const EPSILON: f64 = 1e-9;

pub const SOLVER_THETA_MIN: f64 = 0.0;
pub const SOLVER_THETA_MAX: f64 = 80.0;
pub const TARGET_HEIGHT_MIN: f64 = 44.5;
pub const TARGET_HEIGHT_MAX: f64 = 78.5;
pub const SERVO_ANGLE_MIN: f64 = 0.0;
pub const SERVO_ANGLE_MAX: f64 = 50.0;
pub const SERVO_ANGLE_OFFSET: f64 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Point2D {
    #[specta(type = specta_typescript::Number)]
    pub x: f64,
    #[specta(type = specta_typescript::Number)]
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LegGeometry {
    #[specta(type = specta_typescript::Number)]
    pub drive_length: f64,
    #[specta(type = specta_typescript::Number)]
    pub upper_length: f64,
    #[specta(type = specta_typescript::Number)]
    pub coupler_length: f64,
    #[specta(type = specta_typescript::Number)]
    pub wheel_link_length: f64,
    #[specta(type = specta_typescript::Number)]
    pub anchor_x: f64,
    #[specta(type = specta_typescript::Number)]
    pub anchor_y: f64,
    #[specta(type = specta_typescript::Number)]
    pub wheel_radius: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LegPose {
    #[specta(type = specta_typescript::Number)]
    pub theta: f64,
    pub anchor: Point2D,
    pub knee: Point2D,
    pub pivot: Point2D,
    pub crank: Point2D,
    pub wheel: Point2D,
    #[specta(type = specta_typescript::Number)]
    pub assembly_margin: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TrajectoryPoint {
    #[specta(type = specta_typescript::Number)]
    pub x: f64,
    #[specta(type = specta_typescript::Number)]
    pub y: f64,
    #[specta(type = specta_typescript::Number)]
    pub theta: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct FirmwareLegTravel {
    #[specta(type = specta_typescript::Number)]
    pub minimum_theta: f64,
    #[specta(type = specta_typescript::Number)]
    pub maximum_theta: f64,
    #[specta(type = specta_typescript::Number)]
    pub minimum_height: f64,
    #[specta(type = specta_typescript::Number)]
    pub maximum_height: f64,
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LegKinematicsProfile {
    pub firmware_travel: Option<FirmwareLegTravel>,
    #[specta(type = specta_typescript::Number)]
    pub theta_min: f64,
    #[specta(type = specta_typescript::Number)]
    pub theta_max: f64,
    pub solver_trajectory: Vec<TrajectoryPoint>,
    pub trajectory: Vec<TrajectoryPoint>,
    pub solver_trace_segments: Vec<Vec<TrajectoryPoint>>,
    pub trace_segments: Vec<Vec<TrajectoryPoint>>,
    pub mechanism_envelope: Vec<Point2D>,
}

pub fn solve_leg_kinematics(geometry: LegGeometry, theta: f64) -> Option<LegPose> {
    let values = [
        geometry.drive_length,
        geometry.upper_length,
        geometry.coupler_length,
        geometry.wheel_link_length,
        geometry.anchor_x,
        geometry.anchor_y,
        geometry.wheel_radius,
        theta,
    ];
    if !values.iter().all(|v| v.is_finite()) {
        return None;
    }
    if geometry.drive_length <= 0.0
        || geometry.upper_length <= 0.0
        || geometry.coupler_length <= 0.0
        || geometry.wheel_link_length <= 0.0
        || geometry.wheel_radius <= 0.0
    {
        return None;
    }

    let radians = theta.to_radians();
    let pivot = Point2D { x: 0.0, y: 0.0 };
    let anchor = Point2D {
        x: geometry.anchor_x,
        y: geometry.anchor_y,
    };
    let crank = Point2D {
        x: geometry.drive_length * radians.cos(),
        y: geometry.drive_length * radians.sin(),
    };

    let dx = crank.x - anchor.x;
    let dy = crank.y - anchor.y;
    let center_distance = dx.hypot(dy);
    let maximum_reach = geometry.upper_length + geometry.coupler_length;
    let minimum_reach = (geometry.upper_length - geometry.coupler_length).abs();
    if center_distance <= EPSILON
        || center_distance > maximum_reach + EPSILON
        || center_distance < minimum_reach - EPSILON
    {
        return None;
    }

    let projection = (geometry.upper_length.powi(2) - geometry.coupler_length.powi(2)
        + center_distance.powi(2))
        / (2.0 * center_distance);
    let height_squared = geometry.upper_length.powi(2) - projection.powi(2);
    if height_squared < -EPSILON {
        return None;
    }

    let intersection_height = height_squared.max(0.0).sqrt();
    let projected_x = anchor.x + projection * dx / center_distance;
    let projected_y = anchor.y + projection * dy / center_distance;
    let knee = Point2D {
        x: projected_x + intersection_height * dy / center_distance,
        y: projected_y - intersection_height * dx / center_distance,
    };
    let extension_ratio = geometry.wheel_link_length / geometry.coupler_length;
    let wheel = Point2D {
        x: crank.x + extension_ratio * (crank.x - knee.x),
        y: crank.y + extension_ratio * (crank.y - knee.y),
    };

    Some(LegPose {
        theta,
        anchor,
        knee,
        pivot,
        crank,
        wheel,
        assembly_margin: (maximum_reach - center_distance).min(center_distance - minimum_reach),
    })
}

pub fn sample_leg_trajectory(
    geometry: LegGeometry,
    minimum_theta: f64,
    maximum_theta: f64,
    step: f64,
) -> Vec<TrajectoryPoint> {
    if !step.is_finite() || step <= 0.0 || maximum_theta < minimum_theta {
        return Vec::new();
    }
    let mut points = Vec::new();
    let mut theta = minimum_theta;
    while theta <= maximum_theta + EPSILON {
        if let Some(pose) = solve_leg_kinematics(geometry, theta.min(maximum_theta)) {
            points.push(TrajectoryPoint {
                x: pose.wheel.x,
                y: pose.wheel.y,
                theta: pose.theta,
            });
        }
        theta += step;
    }
    let last_theta = points.last().map(|p| p.theta);
    if last_theta.is_none_or(|last| maximum_theta - last > EPSILON) {
        if let Some(final_pose) = solve_leg_kinematics(geometry, maximum_theta) {
            points.push(TrajectoryPoint {
                x: final_pose.wheel.x,
                y: final_pose.wheel.y,
                theta: final_pose.theta,
            });
        }
    }
    points
}

/// Mirrors `LegKinematics::getMotorAngleForHeight`, including its 15 iterations.
pub fn solve_motor_angle_for_height(geometry: LegGeometry, target_height: f64) -> Option<f64> {
    if !target_height.is_finite() {
        return None;
    }
    let mut minimum = SOLVER_THETA_MIN;
    let mut maximum = SOLVER_THETA_MAX;
    let mut middle = minimum;
    let mut found_pose = false;

    for _ in 0..15 {
        middle = (minimum + maximum) / 2.0;
        let Some(pose) = solve_leg_kinematics(geometry, middle) else {
            maximum = middle;
            continue;
        };
        if pose.wheel.y < 0.0 {
            maximum = middle;
            continue;
        }
        found_pose = true;
        if pose.wheel.y < target_height {
            minimum = middle;
        } else {
            maximum = middle;
        }
    }
    found_pose.then_some(middle)
}

pub fn firmware_leg_travel(geometry: LegGeometry) -> Option<FirmwareLegTravel> {
    let minimum_from_height = solve_motor_angle_for_height(geometry, TARGET_HEIGHT_MIN)?;
    let maximum_from_height = solve_motor_angle_for_height(geometry, TARGET_HEIGHT_MAX)?;

    let minimum_theta = SOLVER_THETA_MIN
        .max(SERVO_ANGLE_MIN + SERVO_ANGLE_OFFSET)
        .max(minimum_from_height);
    let maximum_theta = SOLVER_THETA_MAX
        .min(SERVO_ANGLE_MAX + SERVO_ANGLE_OFFSET)
        .min(maximum_from_height);
    if maximum_theta < minimum_theta {
        return None;
    }

    let minimum_pose = solve_leg_kinematics(geometry, minimum_theta)?;
    let maximum_pose = solve_leg_kinematics(geometry, maximum_theta)?;
    Some(FirmwareLegTravel {
        minimum_theta,
        maximum_theta,
        minimum_height: minimum_pose.wheel.y,
        maximum_height: maximum_pose.wheel.y,
    })
}

pub fn split_trajectory(
    points: &[TrajectoryPoint],
    maximum_theta_gap: f64,
) -> Vec<Vec<TrajectoryPoint>> {
    let mut segments: Vec<Vec<TrajectoryPoint>> = Vec::new();
    for &point in points {
        match segments.last_mut() {
            Some(current)
                if current
                    .last()
                    .is_some_and(|prev| point.theta - prev.theta <= maximum_theta_gap) =>
            {
                current.push(point);
            }
            _ => segments.push(vec![point]),
        }
    }
    segments
}

pub fn compute_leg_profile(geometry: LegGeometry) -> LegKinematicsProfile {
    let firmware_travel = firmware_leg_travel(geometry);
    let theta_min = firmware_travel
        .map(|travel| (travel.minimum_theta * 10.0).ceil() / 10.0)
        .unwrap_or(SOLVER_THETA_MIN);
    let theta_max = firmware_travel
        .map(|travel| (travel.maximum_theta * 10.0).floor() / 10.0)
        .unwrap_or(SOLVER_THETA_MAX);
    let solver_trajectory =
        sample_leg_trajectory(geometry, SOLVER_THETA_MIN, SOLVER_THETA_MAX, 1.0);
    let trajectory = sample_leg_trajectory(geometry, theta_min, theta_max, 0.5);
    let solver_trace_segments = split_trajectory(&solver_trajectory, 1.5);
    let trace_segments = split_trajectory(&trajectory, 1.5);
    let mut mechanism_envelope = Vec::with_capacity(solver_trajectory.len() * 4);
    for point in &solver_trajectory {
        if let Some(pose) = solve_leg_kinematics(geometry, point.theta) {
            mechanism_envelope.push(pose.anchor);
            mechanism_envelope.push(pose.knee);
            mechanism_envelope.push(pose.crank);
            mechanism_envelope.push(pose.wheel);
        }
    }
    LegKinematicsProfile {
        firmware_travel,
        theta_min,
        theta_max,
        solver_trajectory,
        trajectory,
        solver_trace_segments,
        trace_segments,
        mechanism_envelope,
    }
}

#[tauri::command]
pub fn leg_kinematics_profile(geometry: LegGeometry) -> LegKinematicsProfile {
    compute_leg_profile(geometry)
}

#[tauri::command]
pub fn leg_kinematics_solve(geometry: LegGeometry, theta: JsF64) -> Option<LegPose> {
    solve_leg_kinematics(geometry, theta.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULT_GEOMETRY: LegGeometry = LegGeometry {
        drive_length: 40.0,
        upper_length: 40.0,
        coupler_length: 20.0,
        wheel_link_length: 50.0,
        anchor_x: 15.0,
        anchor_y: -20.0,
        wheel_radius: 10.0,
    };

    fn distance(a: Point2D, b: Point2D) -> f64 {
        (b.x - a.x).hypot(b.y - a.y)
    }

    fn firmware_servo_angle(theta: f64) -> f64 {
        (theta - SERVO_ANGLE_OFFSET).clamp(SERVO_ANGLE_MIN, SERVO_ANGLE_MAX)
    }

    #[test]
    fn preserves_python_link_lengths_and_wheel_coordinates() {
        let pose = solve_leg_kinematics(DEFAULT_GEOMETRY, 45.0).unwrap();
        assert!((distance(pose.pivot, pose.crank) - 40.0).abs() < 1e-8);
        assert!((distance(pose.anchor, pose.knee) - 40.0).abs() < 1e-8);
        assert!((distance(pose.knee, pose.crank) - 20.0).abs() < 1e-8);
        assert!((distance(pose.crank, pose.wheel) - 50.0).abs() < 1e-8);
        assert!((pose.wheel.x - 0.4285).abs() < 1e-3);
        assert!((pose.wheel.y - 69.8060).abs() < 1e-3);
    }

    #[test]
    fn unreachable_geometry_returns_none() {
        let mut geometry = DEFAULT_GEOMETRY;
        geometry.anchor_x = 200.0;
        assert!(solve_leg_kinematics(geometry, 45.0).is_none());
    }

    #[test]
    fn samples_clean_trajectory_over_reachable_range() {
        let points = sample_leg_trajectory(DEFAULT_GEOMETRY, 0.0, 120.0, 2.0);
        assert_eq!(points.len(), 41);
        assert!(points
            .iter()
            .all(|p| p.x.is_finite() && p.y.is_finite() && p.theta.is_finite()));
    }

    #[test]
    fn reproduces_firmware_inverse_solver_and_three_layer_limits() {
        assert!(
            (solve_motor_angle_for_height(DEFAULT_GEOMETRY, 44.5).unwrap() - 11.189).abs() < 1e-3
        );
        assert!(
            (solve_motor_angle_for_height(DEFAULT_GEOMETRY, 78.5).unwrap() - 60.408).abs() < 1e-3
        );

        let travel = firmware_leg_travel(DEFAULT_GEOMETRY).unwrap();
        assert!((travel.minimum_theta - 11.189).abs() < 1e-3);
        assert_eq!(travel.maximum_theta, 60.0);
        assert!((travel.minimum_height - 44.5).abs() < 1e-2);
        assert!((travel.maximum_height - 78.293).abs() < 1e-3);
        assert!((firmware_servo_angle(travel.minimum_theta) - 1.189).abs() < 1e-3);
        assert_eq!(firmware_servo_angle(80.0), 50.0);
    }
}
