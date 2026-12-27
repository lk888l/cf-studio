#![forbid(unsafe_code)]

pub mod protocol;
pub mod types;
pub mod workflow;

pub use protocol::*;
pub use types::*;
pub use workflow::*;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::f64::consts::PI;
    use std::time::Duration;

    const V5_STATUS: &str = include_str!("../../../../src/lib/__fixtures__/knob-v5-status.json");
    const V8_STATUS: &str = include_str!("../../../../src/lib/__fixtures__/knob-v8-status.json");
    const V20_STATUS: &str = include_str!("../../../../src/lib/__fixtures__/knob-v20-status.json");
    const V21_STATUS: &str = include_str!("../../../../src/lib/__fixtures__/knob-v21-status.json");
    const V21_DEFAULTS: &str =
        include_str!("../../../../src/lib/__fixtures__/knob-v21-defaults.json");
    const V22_STATUS: &str = include_str!("../../../../src/lib/__fixtures__/knob-v22-status.json");
    const V32_STATUS: &str = include_str!("../../../../src/lib/__fixtures__/knob-v32-status.json");
    const V22_DEFAULTS: &str =
        include_str!("../../../../src/lib/__fixtures__/knob-v22-defaults.json");
    const REF_MODES_STATUS: &str =
        include_str!("../../../../src/lib/__fixtures__/knob-reference-modes-status.json");

    fn parse_json(raw: &str) -> Value {
        serde_json::from_str(raw).unwrap()
    }

    #[test]
    fn cogging_changes_are_independent_of_modes_and_preserve_the_wire_config() {
        let mut wire = parse_json(V32_STATUS);
        wire["state"] = json!("active");
        wire["config"]["cogging"]["device_extension"] = json!(42);
        let parsed = parse_knob_telemetry(wire.clone()).unwrap();
        let sample = &parsed.telemetry;
        let table = sample.cogging.as_ref().unwrap();
        assert!(table.valid && !table.active);
        assert_eq!(table.points, 512);
        assert_eq!(sample.cogging_report.as_ref().unwrap().stage, "not_run");
        let payload =
            |c: &KnobConfig| knob_configure_payload(c, sample, &parsed.wire_config).unwrap();
        let mut draft = knob_editable_config(&sample.config);
        draft.mode = 16;
        assert!(payload(&draft).get("cogging").is_none());
        draft.mode = sample.config.mode;
        let group = draft.cogging.as_mut().unwrap();
        group.gain = 0.8;
        group.mode_mask = (1 << 16) | (1 << 3);
        group.enabled = true;
        group.static_enabled = true;
        let cfg = payload(&draft);
        assert_eq!(
            cfg["cogging"],
            json!({
                "gain":0.8, "mode_mask":65544, "enabled":true, "static_enabled":true,
                "current_limit":wire["config"]["cogging"]["current_limit"], "device_extension":42
            })
        );
        assert_eq!(cfg["current_limit"], wire["config"]["current_limit"]);
        assert!(cfg.get("frictionless").is_none() && cfg.get("reference_modes").is_none());
        validate_knob_request_size(&json!({"op":"configure","config":cfg})).unwrap();
        draft.cogging.as_mut().unwrap().current_limit = 0.1;
        assert_eq!(payload(&draft)["cogging"]["current_limit"], 0.1);
        draft.cogging = None;
        assert!(payload(&draft).get("cogging").is_none());
    }

    #[test]
    fn cogging_limits_and_capabilities_are_checked_before_writing() {
        let mut wire = parse_json(V32_STATUS);
        for (key, bad) in [
            ("gain", json!(-0.1)),
            ("gain", json!(1.01)),
            ("current_limit", json!(0.1001)),
            ("mode_mask", json!(131072)),
            ("mode_mask", json!(-1)),
            ("mode_mask", json!(0.5)),
            ("enabled", json!("true")),
            ("static_enabled", json!(1)),
        ] {
            let mut malformed = wire.clone();
            malformed["config"]["cogging"][key] = bad;
            assert!(parse_knob_telemetry(malformed).is_err(), "{key}");
        }
        wire["cogging"]["valid"] = json!(false);
        wire["config"]["cogging"]["current_limit"] = json!(fround(0.1));
        let parsed = parse_knob_telemetry(wire).unwrap();
        let sample = &parsed.telemetry;
        let mut draft = knob_editable_config(&sample.config);
        let check = |c: &KnobConfig| knob_configure_payload(c, sample, &parsed.wire_config);
        draft.cogging.as_mut().unwrap().enabled = true;
        assert!(check(&draft).unwrap_err().contains("标定"));
        draft.cogging.as_mut().unwrap().enabled = false;
        draft.cogging.as_mut().unwrap().gain = f64::NAN;
        assert!(check(&draft).is_err());
        draft.cogging.as_mut().unwrap().gain = 0.8;
        assert!(check(&draft).is_ok());
        let legacy = parse_knob_telemetry(parse_json(V22_STATUS)).unwrap();
        let mut old = knob_editable_config(&legacy.telemetry.config);
        old.cogging = draft.cogging;
        assert!(knob_configure_payload(&old, &legacy.telemetry, &legacy.wire_config).is_err());
    }

    #[test]
    fn detent_limits_do_not_replace_configured_values() {
        let mut wire = base_packet();
        let original = parse_knob_telemetry(wire.clone()).unwrap().telemetry.config;
        wire["detent_limits"] = json!({
            "speed": 26.5, "current_limit": 0.35, "strength_limit": 24, "damping_floor": 0.015
        });
        let sample = parse_knob_telemetry(wire.clone()).unwrap().telemetry;
        let limits = sample.detent_limits.unwrap();
        assert_eq!(limits.current_limit, 0.35);
        assert_eq!(sample.config, original);
        assert_eq!(limits.spring_limit, None);
        wire["detent_limits"]["spring_limit"] = json!(0.33);
        wire["detent_limits"]["reversal_speed"] = json!(5.3);
        let fresh = parse_knob_telemetry(wire.clone()).unwrap().telemetry;
        let updated = fresh.detent_limits.unwrap();
        assert_eq!(updated.spring_limit, Some(0.33));
        assert_eq!(updated.reversal_speed, Some(5.3));
        wire["detent_limits"]["reversal_speed"] = json!(-1);
        assert!(parse_knob_telemetry(wire.clone()).is_err());
        wire["detent_limits"]["reversal_speed"] = json!(0);
        wire["detent_limits"]["strength_limit"] = json!(-1);
        assert!(parse_knob_telemetry(wire).is_err());
    }

    #[test]
    fn voltage_step_counts_are_optional_unsigned_values() {
        let mut wire = base_packet();
        let parsed = parse_knob_telemetry(wire.clone()).unwrap().telemetry;
        assert_eq!(parsed.bus_voltage_comparisons, None);
        wire["bus_voltage_comparisons"] = json!(1500);
        wire["bus_voltage_raw_steps"] = json!(6);
        wire["bus_voltage_filtered_steps"] = json!(0);
        let parsed = parse_knob_telemetry(wire.clone()).unwrap().telemetry;
        assert_eq!(parsed.bus_voltage_comparisons, Some(1500));
        assert_eq!(parsed.bus_voltage_raw_steps, Some(6));
        assert_eq!(parsed.bus_voltage_filtered_steps, Some(0));
        wire["bus_voltage_raw_steps"] = json!(-1);
        assert!(parse_knob_telemetry(wire).is_err());
    }

    #[test]
    fn zero_current_diagnostics_are_optional_and_per_phase() {
        let mut wire = base_packet();
        wire["offset_noise_a"] = json!([0.019, 0.03, 0.026]);
        wire["offset_drift_a"] = json!([0, 0.022678, 0]);
        wire["endstop_released_turns"] = json!(10);
        let parsed = parse_knob_telemetry(wire.clone()).unwrap().telemetry;
        assert_eq!(parsed.offset_noise_a.unwrap()[2], 0.026);
        assert_eq!(parsed.offset_drift_a.unwrap()[1], 0.022678);
        assert_eq!(parsed.endstop_released_turns, Some(10));
        wire["endstop_released_turns"] = json!(1.5);
        assert!(parse_knob_telemetry(wire.clone()).is_err());
        wire["endstop_released_turns"] = json!(0);
        for key in ["offset_noise_a", "offset_drift_a"] {
            for bad in [json!([0, 0]), json!([0, -0.001, 0])] {
                wire[key] = bad;
                assert!(parse_knob_telemetry(wire.clone()).is_err());
            }
            wire[key] = json!([0, 0, 0]);
        }
        assert!(parse_knob_telemetry(wire).is_ok());
    }

    #[test]
    fn current_estimate_is_separate_from_adc_telemetry() {
        let mut wire = base_packet();
        let measured = parse_knob_telemetry(wire.clone()).unwrap().telemetry;
        wire["current_observer"] = json!({
            "mode":"ekf_ff", "valid":true, "used":true, "id":0.004, "iq":0.013,
            "common_a":-0.009
        });
        let parsed = parse_knob_telemetry(wire.clone()).unwrap().telemetry;
        assert_eq!(parsed.iq, measured.iq);
        let observer = parsed.current_observer.unwrap();
        assert_eq!(observer.iq, 0.013);
        assert_eq!(observer.common_a, Some(-0.009));
        assert_eq!(observer.downweighted, None);
        assert_eq!(observer.recovery_limited, None);
        wire["current_observer"]["updates"] = json!(12530);
        wire["current_observer"]["downweighted"] = json!(157);
        wire["current_observer"]["mismatches"] = json!(8);
        wire["current_observer"]["fallback_limited"] = json!(5);
        wire["current_observer"]["recovery_limited"] = json!(12);
        let counters = parse_knob_telemetry(wire.clone())
            .unwrap()
            .telemetry
            .current_observer
            .unwrap();
        assert_eq!(counters.updates, Some(12530));
        assert_eq!(counters.downweighted, Some(157));
        assert_eq!(counters.mismatches, Some(8));
        assert_eq!(counters.fallback_limited, Some(5));
        assert_eq!(counters.recovery_limited, Some(12));
        wire["current_observer"]["recovery_limited"] = json!(-1);
        assert!(parse_knob_telemetry(wire.clone()).is_err());
        wire["current_observer"]["recovery_limited"] = json!(0);
        wire["current_observer"]["fallback_limited"] = json!(-1);
        assert!(parse_knob_telemetry(wire.clone()).is_err());
        wire["current_observer"]["fallback_limited"] = json!(0);
        wire["current_observer"]["valid"] = json!(false);
        assert!(parse_knob_telemetry(wire).is_err());
    }

    #[test]
    fn fault_context_is_optional_and_independent_of_current_trip() {
        let mut wire = base_packet();
        wire["state"] = json!("fault");
        wire["fault"] = json!("calibration_alignment_unstable");
        wire["calibration_report"] = json!({
            "stage":"failed", "passed":false, "error":"calibration_alignment_unstable"
        });
        let old = parse_knob_telemetry(wire.clone()).unwrap().telemetry;
        assert_eq!(old.fault_from, None);
        assert_eq!(old.calibration_report.unwrap().mechanical_range, None);
        assert_eq!(knob_error_message(&old.fault), "校准对齐时转子未停稳");

        wire["fault_from"] = json!("align");
        wire["fault_motion"] = json!({"angle":1.25,"velocity":0.1,"velocity_fast":-1.1});
        wire["calibration_report"]["mechanical_range"] = json!(0.012);
        wire["calibration_report"]["mechanical_range_limit"] = json!(0.0035);
        let sample = parse_knob_telemetry(wire.clone()).unwrap().telemetry;
        assert_eq!(sample.fault_from, Some(KnobRunState::Align));
        let motion = sample.fault_motion.unwrap();
        assert_eq!(motion.velocity_fast, -1.1);
        assert_eq!(motion.recent_speed, None);
        wire["fault_motion"]["recent_speed"] = json!(28.75);
        wire["fault_motion"]["reversal_speed"] = json!(21.5);
        wire["fault_motion"]["target"] = json!(-0.2);
        let motion = parse_knob_telemetry(wire.clone())
            .unwrap()
            .telemetry
            .fault_motion
            .unwrap();
        assert_eq!(motion.recent_speed, Some(28.75));
        assert_eq!(motion.reversal_speed, Some(21.5));
        assert_eq!(motion.target, Some(-0.2));
        let report = sample.calibration_report.unwrap();
        assert_eq!(report.mechanical_range, Some(0.012));
        assert_eq!(report.mechanical_range_limit, Some(0.0035));

        for (path, value) in [
            ("/fault_from", json!("fault")),
            ("/fault_motion/recent_speed", json!(-1)),
            ("/fault_motion/reversal_speed", json!("3")),
            ("/fault_motion/target", json!(6)),
            ("/state", json!("active")),
            ("/calibration_report/mechanical_range", json!(-0.01)),
            ("/calibration_report/mechanical_range_limit", json!(0)),
        ] {
            let mut invalid = wire.clone();
            *invalid.pointer_mut(path).unwrap() = value;
            assert!(parse_knob_telemetry(invalid).is_err());
        }
    }

    #[test]
    fn g431_writes_only_changed_fields_and_accepts_device_preset_names() {
        let mut wire = parse_json(V22_STATUS);
        wire["firmware"] = json!("stm32g431-g2208-v1");
        wire["motion_presets"] = json!(["细分", "自定义 A"]);
        let parsed = parse_knob_telemetry(wire.clone()).unwrap();
        let sample = &parsed.telemetry;
        assert_eq!(sample.motion_presets.as_ref().unwrap()[1], "自定义 A");
        let payload =
            |c: &KnobConfig| knob_configure_payload(c, sample, &parsed.wire_config).unwrap();
        let mut draft = knob_editable_config(&sample.config);
        assert_eq!(payload(&draft), json!({}));
        draft.mode = if draft.mode == 1 { 2 } else { 1 };
        assert_eq!(payload(&draft), json!({"mode": draft.mode}));
        draft.mode = sample.config.mode;
        draft.current_limit = sample.config.current_limit * 0.9;
        assert_eq!(
            payload(&draft),
            json!({"current_limit":draft.current_limit})
        );
        draft.current_limit = sample.config.current_limit;
        draft.frictionless.as_mut().unwrap().scale = 0.284;
        let mut expected = wire["config"]["frictionless"].clone();
        expected["scale"] = json!(0.284);
        assert_eq!(payload(&draft), json!({"frictionless":expected}));
        for invalid in [
            json!([""]),
            json!(["A", " A "]),
            json!(["a\nb"]),
            json!(["x".repeat(97)]),
            json!([22]),
        ] {
            wire["motion_presets"] = invalid;
            assert!(parse_knob_telemetry(wire.clone()).is_err());
        }
    }

    fn base_packet() -> Value {
        let mut cfg = parse_json(V5_STATUS)["config"].clone();
        cfg["voltage_limit"] = json!(2.35);
        cfg["strength"] = json!(10);
        json!({
            "device": "smartknob-s3",
            "protocol": 1,
            "ok": true,
            "state": "idle",
            "current_valid": false,
            "fault": "none",
            "angle": 0,
            "velocity": 0,
            "position": 0,
            "sub_position": 0,
            "iq": 0,
            "id_current": 0,
            "target": 0,
            "magnet": 32,
            "rejected_samples": 0,
            "sample_us": 8,
            "loop_us": 180,
            "currents": [0, 0, 0],
            "sense_volts": [1.65, 1.65, 1.65],
            "offsets": [1.65, 1.65, 1.65],
            "duty": [0, 0, 0],
            "config": cfg,
            "calibration": { "valid": false, "direction": 1, "pole_pairs": 7, "electrical_zero": 0 }
        })
    }

    fn reference_bank_json() -> Value {
        let mut bank = serde_json::Map::new();
        for mode in 4..=15 {
            bank.insert(
                mode.to_string(),
                json!({
                    "bounded": mode > 5,
                    "position": 0,
                    "min_position": 0,
                    "max_position": if mode > 5 { 31 } else { -1 },
                    "width": fround(PI / 18.0),
                    "endstop": 1,
                    "snap": fround(0.55),
                    "bias": 0,
                    "strength": if mode == 4 { 0 } else { 20 },
                    "damping": fround(0.1),
                    "scale": fround(0.0875),
                    "friction": 0,
                    "click": 0,
                    "magnetic_positions": if mode == 14 { json!([2, 10, 21, 22]) } else { json!([]) }
                }),
            );
        }
        Value::Object(bank)
    }

    fn editable_reference_packet() -> Value {
        let mut pkt = parse_json(REF_MODES_STATUS);
        pkt["state"] = json!("idle");
        pkt["reference_config_version"] = json!(1);
        pkt["reference_current_limit"] = json!(fround(0.45));
        pkt["config"]["reference_modes"] = reference_bank_json();
        pkt
    }

    #[test]
    fn parses_all_eight_golden_fixtures_losslessly() {
        for (name, raw) in [
            ("v5", V5_STATUS),
            ("v8", V8_STATUS),
            ("v20", V20_STATUS),
            ("v21", V21_STATUS),
            ("v21-defaults", V21_DEFAULTS),
            ("v22", V22_STATUS),
            ("v22-defaults", V22_DEFAULTS),
            ("ref-modes", REF_MODES_STATUS),
        ] {
            let parsed = parse_knob_telemetry(parse_json(raw))
                .unwrap_or_else(|e| panic!("fixture {name} failed: {e}"));
            let s = &parsed.telemetry;
            assert!(
                validate_knob_config(
                    &s.config,
                    knob_current_limit_max(Some(s)),
                    knob_strength_max(Some(s)),
                    knob_voltage_limit_max(s.config.bus_voltage, Some(s)),
                    knob_mode_count(Some(s)),
                    s.reference_config_version.unwrap_or(1),
                )
                .is_none(),
                "fixture {name} config failed validation"
            );
        }
    }

    #[test]
    fn normalizes_float32_boundaries_and_sense_gain() {
        let mut p = base_packet();
        p["config"]["sense_gain"] = json!(0.15000000596046448);
        p["config"]["current_limit"] = json!(fround(0.8));
        p["config"]["width"] = json!(fround(PI));
        p["config"]["bus_voltage"] = json!(fround(11.62));
        let parsed = parse_knob_telemetry(p).unwrap();
        let cfg = &parsed.telemetry.config;
        assert_eq!(cfg.sense_gain, 0.15);
        assert_eq!(cfg.current_limit, 0.8);
        assert_eq!(cfg.bus_voltage, 11.62);
        assert_eq!(cfg.width, PI);
        assert!(validate_knob_config(
            cfg,
            MAX_KNOB_CURRENT,
            MAX_KNOB_STRENGTH,
            knob_voltage_limit_max(cfg.bus_voltage, None),
            4,
            1
        )
        .is_none());

        let mut fine = base_packet();
        fine["config"]["width"] = json!(fround(PI / 180.0));
        fine["config"]["current_limit"] = json!(fround(0.02));
        let fine_parsed = parse_knob_telemetry(fine).unwrap();
        assert_eq!(fine_parsed.telemetry.config.width, PI / 180.0);
        assert_eq!(fine_parsed.telemetry.config.current_limit, 0.02);
    }

    #[test]
    fn rejects_invalid_identity_control_unavailable_and_calibration() {
        let mut other = base_packet();
        other["device"] = json!("other");
        assert!(parse_knob_telemetry(other).is_err());

        let mut unavail = base_packet();
        unavail["ok"] = json!(false);
        unavail["error"] = json!("control_unavailable");
        assert!(parse_knob_telemetry(unavail)
            .unwrap_err()
            .contains("控制任务不可用"));

        let mut bad_cal = base_packet();
        bad_cal["calibration"]["direction"] = json!("1");
        assert!(parse_knob_telemetry(bad_cal)
            .unwrap_err()
            .contains("无效校准状态"));

        let mut bad_pp = base_packet();
        bad_pp["calibration"]["pole_pairs"] = json!(11);
        assert!(parse_knob_telemetry(bad_pp).is_err());
    }

    #[test]
    fn validates_and_rejects_malformed_usb_wheel_telemetry() {
        let plain = parse_knob_telemetry(parse_json(V22_STATUS))
            .unwrap()
            .telemetry;
        assert!(plain.usb_wheel.is_none());

        let valid_wheel = json!({
            "supported": true,
            "enabled": false,
            "mounted": true,
            "suspended": false,
            "ready": false,
            "steps_per_turn": 36,
            "reports": 0,
            "steps": 0
        });
        let mut with_wheel = parse_json(V22_STATUS);
        with_wheel["transport"] = json!("usb_otg_cdc");
        with_wheel["usb_wheel"] = valid_wheel.clone();
        let parsed = parse_knob_telemetry(with_wheel).unwrap().telemetry;
        assert_eq!(parsed.transport, Some(KnobTransportKind::UsbOtgCdc));
        let w = parsed.usb_wheel.expect("usb_wheel should parse");
        assert!(w.supported);
        assert!(!w.enabled);
        assert!(w.mounted);
        assert!(!w.suspended);
        assert!(!w.ready);
        assert_eq!(w.steps_per_turn, 36.0);
        let serialized = serde_json::to_value(&w).unwrap();
        assert!(serialized.get("output_mode").is_none());
        assert!(serialized.get("touchpad_units_per_turn").is_none());
        assert!(knob_wheel_gain_bounds(Some(&w)).is_err());
        assert_eq!(w.reports, 0);
        assert_eq!(w.steps, 0);

        let mut bad_cases: Vec<Value> = vec![json!(null), json!([]), json!({})];
        for (field, bad_val) in [
            ("enabled", json!(1)),
            ("mounted", json!("yes")),
            ("steps_per_turn", json!(0)),
            ("reports", json!(-1)),
            ("steps", json!(0.5)),
            ("steps", json!(0x1_0000_0000_u64)),
            ("output_mode", json!("mouse")),
            ("output_mode", json!(null)),
            ("touchpad_units_per_turn", json!("4320")),
            ("touchpad_units_per_turn", json!(0)),
        ] {
            let mut mutated = valid_wheel.clone();
            mutated[field] = bad_val;
            bad_cases.push(mutated);
        }

        for bad in bad_cases {
            let mut pkt = parse_json(V22_STATUS);
            pkt["usb_wheel"] = bad;
            assert!(
                parse_knob_telemetry(pkt).unwrap_err().contains("usb_wheel"),
                "expected usb_wheel validation error"
            );
        }
    }

    #[test]
    fn wheel_speed_capabilities_accept_fractional_ticks_and_legacy_packets() {
        let mut packet = parse_json(V22_STATUS);
        for multiplier in [1, 120] {
            for gain in [0.1, 0.125, 1.0, 10.0] {
                packet["usb_wheel"] = json!({
                    "supported":true, "enabled":false, "mounted":true, "suspended":false, "ready":false,
                    "steps_per_turn":36.0 * gain, "reports":12, "steps":1440,
                    "high_resolution_supported":true, "resolution_multiplier":multiplier,
                    "gain":gain, "gain_min":0.1, "gain_max":10
                });
                let parsed = parse_knob_telemetry(packet.clone()).unwrap().telemetry;
                let wheel = parsed.usb_wheel.unwrap();
                assert_eq!(wheel.steps_per_turn, 36.0 * gain);
                assert_eq!(wheel.steps, 1440);
                assert_eq!(wheel.resolution_multiplier, Some(multiplier));
                assert_eq!(knob_wheel_gain_bounds(Some(&wheel)).unwrap(), (0.1, 10.0));
            }
        }
        let complete = packet.clone();
        for field in [
            "high_resolution_supported",
            "resolution_multiplier",
            "gain",
            "gain_min",
            "gain_max",
        ] {
            let mut partial = complete.clone();
            partial["usb_wheel"].as_object_mut().unwrap().remove(field);
            let parsed = parse_knob_telemetry(partial).unwrap().telemetry;
            assert!(knob_wheel_gain_bounds(parsed.usb_wheel.as_ref()).is_err());
        }
        for (field, invalid) in [
            ("high_resolution_supported", json!(1)),
            ("resolution_multiplier", json!(2)),
            ("resolution_multiplier", json!(120.5)),
            ("gain", json!(null)),
            ("gain", json!("1")),
            ("gain", json!(0.099)),
            ("gain", json!(10.001)),
            ("gain_min", json!(0)),
            ("gain_max", json!(11)),
            ("gain_max", json!(0.1)),
            ("steps_per_turn", json!(36)),
        ] {
            let mut invalid_packet = complete.clone();
            invalid_packet["usb_wheel"][field] = invalid;
            assert!(
                parse_knob_telemetry(invalid_packet)
                    .unwrap_err()
                    .contains("usb_wheel"),
                "{field}"
            );
        }
        for gain in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            0.0,
            0.099,
            10.001,
        ] {
            assert!(validate_knob_wheel_gain(gain).is_err());
        }
        for gain in [0.1, 0.125, 1.0, 10.0] {
            assert!(validate_knob_wheel_gain(gain).is_ok());
        }
        for invalid in [
            json!({}),
            json!({"gain": null}),
            json!({"gain": "1"}),
            json!({"gain":1,"enabled":true}),
        ] {
            assert!(serde_json::from_value::<KnobWheelConfig>(invalid).is_err());
        }
    }

    #[test]
    fn v27_negotiated_scroll_route_survives_parse_and_ipc_serialization() {
        let mut packet = base_packet();
        // Both routes can report the same wheel multiplier and touchpad mapping.
        for (mode, expected) in [
            ("touchpad", KnobWheelOutputMode::Touchpad),
            ("wheel", KnobWheelOutputMode::Wheel),
        ] {
            packet["usb_wheel"] = json!({
                "supported":true, "enabled":true, "mounted":true, "suspended":false, "ready":true,
                "steps_per_turn":44.4375, "reports":12, "steps":1440,
                "high_resolution_supported":true, "resolution_multiplier":120,
                "gain":1.234375, "gain_min":0.1, "gain_max":10,
                "output_mode":mode, "touchpad_units_per_turn":5332.5
            });
            let sample = parse_knob_telemetry(packet.clone()).unwrap().telemetry;
            let wheel = sample.usb_wheel.as_ref().unwrap();
            assert_eq!(wheel.output_mode, Some(expected));
            assert_eq!(wheel.touchpad_units_per_turn, Some(5332.5));
            assert_eq!(knob_wheel_gain_bounds(Some(wheel)).unwrap(), (0.1, 10.0));
            let ipc = serde_json::to_value(sample).unwrap();
            assert_eq!(ipc["usb_wheel"]["output_mode"], mode);
            assert_eq!(ipc["usb_wheel"]["touchpad_units_per_turn"], 5332.5);
        }
    }

    #[test]
    fn v25_recorded_wheel_gain_preserves_float32_fields_and_normalizes_input_bounds() {
        // Unmodified full device replies: first-v25.json and wheel-protocol.json snapshots[0].
        for (raw, gain) in [
            (
                include_str!("../../../../src/lib/__fixtures__/knob-v25-status.json"),
                1.0,
            ),
            (
                include_str!("../../../../src/lib/__fixtures__/knob-v25-wheel-min-status.json"),
                fround(0.1),
            ),
        ] {
            let wire = parse_json(raw);
            let parsed = parse_knob_telemetry(wire.clone()).unwrap();
            let sample = parsed.telemetry;
            let wheel = sample.usb_wheel.as_ref().unwrap();
            assert_eq!(sample.firmware.as_deref(), Some("dma-v25-smooth-wheel"));
            assert_eq!(sample.state, KnobRunState::Fault);
            assert_eq!(sample.fault, "encoder_crc");
            assert_eq!(sample.duty, [0.0, 0.0, 0.0]);
            assert!(!wheel.enabled);
            assert_eq!(wheel.resolution_multiplier, Some(120));
            assert_eq!(wheel.gain, Some(gain));
            assert_eq!(wheel.gain_min, Some(fround(0.1)));
            assert!(wheel.gain_min.unwrap() > 0.1);
            assert_eq!(wheel.gain_max, Some(10.0));
            assert_eq!(
                wheel.steps_per_turn,
                wire["usb_wheel"]["steps_per_turn"].as_f64().unwrap()
            );
            let (min, max) = knob_wheel_gain_bounds(Some(wheel)).unwrap();
            assert_eq!((min, max), (0.1, 10.0));
            assert!((min..=max).contains(&0.1));
            assert_eq!(parsed.wire_config, wire["config"]);
            assert_eq!(
                serde_json::to_value(&sample.calibration).unwrap(),
                wire["calibration"]
            );
        }
    }

    #[test]
    fn v20_fractional_carrier_frequencies_and_integer_guards() {
        let v20 = parse_knob_telemetry(parse_json(V20_STATUS))
            .unwrap()
            .telemetry;
        assert_eq!(v20.firmware.as_deref(), Some("dma-v20-15k-sampling"));
        assert_eq!(v20.control_nominal_hz, Some(3750.937744140625));
        assert_eq!(v20.encoder_nominal_hz, Some(2500.625244140625));
        assert_eq!(v20.pwm_hz, Some(15003));
        assert_eq!(v20.pwm_actual_hz, Some(15003.7509765625));
        assert_eq!(v20.control_carrier_divider, Some(4));
        assert_eq!(v20.encoder_carrier_divider, Some(6));

        for key in [
            "pwm_hz",
            "control_carrier_divider",
            "encoder_carrier_divider",
        ] {
            for bad in [json!(0), json!(-1), json!(4.5), json!("4"), json!(null)] {
                let mut pkt = parse_json(V20_STATUS);
                pkt[key] = bad;
                assert!(parse_knob_telemetry(pkt).unwrap_err().contains(key));
            }
        }
    }

    #[test]
    fn v5_zero_clamp_and_v8_automatic_voltage_contracts() {
        let v5 = parse_knob_telemetry(parse_json(V5_STATUS)).unwrap();
        assert_eq!(v5.telemetry.config.bus_voltage, 19.4);
        assert_eq!(v5.telemetry.pwm_zero_clamp, Some(true));
        assert_eq!(v5.telemetry.bus_voltage_sensing, Some(true));
        assert!(
            (knob_voltage_limit_max(19.4, Some(&v5.telemetry)) - 19.4 * 0.7 / 3.0_f64.sqrt()).abs()
                < 1e-6
        );

        let v8 = parse_knob_telemetry(parse_json(V8_STATUS)).unwrap();
        assert_eq!(v8.telemetry.voltage_limit_automatic, Some(true));
        assert_eq!(v8.telemetry.config.voltage_limit, None);

        // Automatic mode rejects explicit voltage_limit in config
        let mut bad_v8 = parse_json(V8_STATUS);
        bad_v8["config"]["voltage_limit"] = json!(2.35);
        assert!(parse_knob_telemetry(bad_v8).is_err());

        // Safe integer overflow rejected
        let mut overflow = parse_json(V8_STATUS);
        overflow["timing_skips"] = json!(9_007_199_254_740_992_u64);
        assert!(parse_knob_telemetry(overflow).is_err());

        // Configure payload omits voltage_limit on v8 and preserves wire voltage_limit on v5
        let mut draft_v8 = v8.telemetry.config.clone();
        draft_v8.mode = 3;
        draft_v8.voltage_limit = Some(999.0);
        let sent_v8 = knob_configure_payload(&draft_v8, &v8.telemetry, &v8.wire_config).unwrap();
        assert!(sent_v8.get("voltage_limit").is_none());
        assert_eq!(sent_v8["mode"], json!(3));

        let mut draft_v5 = knob_editable_config(&v5.telemetry.config);
        draft_v5.mode = 2;
        draft_v5.voltage_limit = Some(999.0);
        let sent_v5 = knob_configure_payload(&draft_v5, &v5.telemetry, &v5.wire_config).unwrap();
        assert_eq!(sent_v5["voltage_limit"], v5.wire_config["voltage_limit"]);
        assert_eq!(sent_v5["mode"], json!(2));
    }

    #[test]
    fn v21_and_v22_reference_modes_diff_utf8_budget_and_extensions() {
        let v21 = parse_knob_telemetry(parse_json(V21_STATUS)).unwrap();
        let v21_def = parse_knob_telemetry(parse_json(V21_DEFAULTS)).unwrap();
        assert_eq!(
            v21.telemetry.config.reference_modes,
            v21_def.telemetry.reference_defaults
        );

        let v22 = parse_knob_telemetry(parse_json(V22_STATUS)).unwrap();
        let v22_def = parse_knob_telemetry(parse_json(V22_DEFAULTS)).unwrap();
        assert_eq!(
            v22.telemetry.firmware.as_deref(),
            Some("dma-v22-independent-detents")
        );
        assert_eq!(
            v22.telemetry.config.reference_modes,
            v22_def.telemetry.reference_defaults
        );

        // Mode-only switch omits reference_modes
        let mut mode_only = v22.telemetry.config.clone();
        mode_only.mode = 12;
        let payload = knob_configure_payload(&mode_only, &v22.telemetry, &v22.wire_config).unwrap();
        assert!(payload.get("reference_modes").is_none());

        // Single reference edit sends only the edited mode and stays under 1900 bytes
        let mut edited = v22.telemetry.config.clone();
        let entry12 = edited
            .reference_modes
            .as_mut()
            .unwrap()
            .get_mut("12")
            .unwrap();
        entry12.click_enabled = Some(true);
        entry12.endstop_damping = Some(0.07);
        entry12.strength = 250.0;
        let sent = knob_configure_payload(&edited, &v22.telemetry, &v22.wire_config).unwrap();
        let ref_obj = sent["reference_modes"].as_object().unwrap();
        assert_eq!(ref_obj.keys().collect::<Vec<_>>(), vec!["12"]);
        assert_eq!(ref_obj["12"]["click_enabled"], json!(true));
        assert_eq!(ref_obj["12"]["endstop_damping"], json!(0.07));
        assert_eq!(ref_obj["12"]["strength"], json!(250.0));
        assert!(knob_configure_request_error(&edited, &v22.telemetry, &v22.wire_config).is_none());

        // Preserves raw unknown extensions and enforces 1900 UTF-8 byte budget
        let mut wire_ext = editable_reference_packet();
        wire_ext["config"]["reference_modes"]["8"]["extension"] = json!("参".repeat(500));
        let parsed_ext = parse_knob_telemetry(wire_ext).unwrap();
        let mut ext_draft = knob_editable_config(&parsed_ext.telemetry.config);
        ext_draft
            .reference_modes
            .as_mut()
            .unwrap()
            .get_mut("8")
            .unwrap()
            .strength = 21.0;
        let err = knob_configure_request_error(
            &ext_draft,
            &parsed_ext.telemetry,
            &parsed_ext.wire_config,
        )
        .unwrap();
        assert!(err.contains("单帧容量"));
    }

    #[test]
    fn v2_reference_validation_and_live_haptics_gating() {
        let v22 = parse_knob_telemetry(parse_json(V22_STATUS)).unwrap();
        let entry = v22.telemetry.config.reference_modes.as_ref().unwrap()["12"].clone();
        assert!(validate_knob_reference_config(
            &KnobReferenceModeConfig {
                strength: 1000.0,
                damping: 0.5,
                ..entry.clone()
            },
            12,
            2
        )
        .is_none());
        assert!(validate_knob_reference_config(
            &KnobReferenceModeConfig {
                strength: 1000.1,
                ..entry.clone()
            },
            12,
            2
        )
        .is_some());
        assert!(validate_knob_reference_config(
            &KnobReferenceModeConfig {
                damping: 0.501,
                ..entry.clone()
            },
            12,
            2
        )
        .is_some());
        assert!(validate_knob_reference_config(
            &KnobReferenceModeConfig {
                strength: 101.0,
                ..entry.clone()
            },
            12,
            1
        )
        .is_some());
        assert!(validate_knob_reference_config(
            &KnobReferenceModeConfig {
                strength: 20.0,
                damping: 5.0,
                ..entry.clone()
            },
            12,
            1
        )
        .is_none());

        // Active without live_haptics_config blocks reference changes
        let mut active_v22 = v22.telemetry.clone();
        active_v22.state = KnobRunState::Active;
        active_v22.live_haptics_config = None;
        let mut draft = active_v22.config.clone();
        draft
            .reference_modes
            .as_mut()
            .unwrap()
            .get_mut("12")
            .unwrap()
            .click_enabled = Some(true);
        assert!(knob_reference_apply_blocked(
            &draft,
            &active_v22.config,
            active_v22.state,
            active_v22.live_haptics_config
        ));
        assert!(
            knob_configure_payload(&draft, &active_v22, &v22.wire_config)
                .unwrap_err()
                .contains("停机")
        );

        // Active WITH live_haptics_config = Some(true) allows reference changes
        active_v22.live_haptics_config = Some(true);
        assert!(!knob_reference_apply_blocked(
            &draft,
            &active_v22.config,
            active_v22.state,
            active_v22.live_haptics_config
        ));
        assert!(knob_configure_payload(&draft, &active_v22, &v22.wire_config).is_ok());
    }

    #[test]
    fn detent_peak_and_magnet_status_decoding() {
        let mut cfg = parse_knob_telemetry(base_packet())
            .unwrap()
            .telemetry
            .config;
        cfg.mode = 1;
        cfg.width = PI / 18.0;
        cfg.snap = 0.55;
        cfg.strength = 5.0;
        cfg.current_limit = 4.5;
        let peak = knob_detent_peak(&cfg, "smart_knob").unwrap();
        assert!((peak.requested - 5.0 * 4.5 * PI / 180.0).abs() < 1e-12);
        assert!(!peak.limited);

        let mut fine = cfg.clone();
        fine.width = PI / 180.0;
        let legacy = knob_detent_peak(&fine, "localized_barrier").unwrap();
        assert!((legacy.requested - 5.0 * 0.5 * PI / 180.0).abs() < 1e-12);

        let mut mt = parse_knob_telemetry(base_packet()).unwrap().telemetry;
        mt.encoder = Some("MT6701".into());
        mt.magnet = 0;
        assert_eq!(knob_magnet_status(Some(&mt)), "磁场正常");
        mt.magnet = 4;
        assert_eq!(knob_magnet_status(Some(&mt)), "磁场正常 · 检测到按压");
        mt.magnet = 8;
        assert_eq!(knob_magnet_status(Some(&mt)), "失去角度跟踪");
        mt.fault = "encoder_crc".into();
        assert_eq!(
            knob_magnet_status(Some(&mt)),
            "磁场状态未知（编码器数据无效）"
        );
    }

    #[test]
    fn editor_rebase_preserves_newer_keystrokes_on_late_ack() {
        let v22 = parse_knob_telemetry(parse_json(V22_STATUS))
            .unwrap()
            .telemetry;
        let mut editor = create_knob_editor(&v22.config);
        let mut sent = editor.draft.clone();
        sent.reference_modes
            .as_mut()
            .unwrap()
            .get_mut("12")
            .unwrap()
            .strength = 30.0;
        let submitted = sent.clone();
        // User typed 31 while 30 was in flight
        editor
            .draft
            .reference_modes
            .as_mut()
            .unwrap()
            .get_mut("12")
            .unwrap()
            .strength = 31.0;
        let acked = acknowledge_knob_editor(&editor, &sent, &sent, Some(&submitted));
        assert_eq!(
            acked.base.reference_modes.as_ref().unwrap()["12"].strength,
            30.0
        );
        assert_eq!(
            acked.draft.reference_modes.as_ref().unwrap()["12"].strength,
            31.0
        );
        assert!(knob_editor_dirty(&acked));
    }

    struct MockStartup {
        sample: KnobTelemetry,
        calibrating: bool,
        enabling: bool,
        calibration_fails: bool,
        save_rejected: bool,
        calls: Vec<String>,
        phases: Vec<String>,
    }

    impl KnobStartupDevice for MockStartup {
        fn status(&mut self) -> Result<KnobTelemetry, String> {
            self.calls.push("status".into());
            if self.calibrating {
                self.sample.state = KnobRunState::Idle;
                self.sample.calibration.valid = !self.calibration_fails;
                self.sample.calibration_report = Some(KnobCalibrationReport {
                    stage: if self.calibration_fails {
                        "failed".into()
                    } else {
                        "complete".into()
                    },
                    error: "none".into(),
                    passed: !self.calibration_fails,
                    cancelled: None,
                    elapsed_s: None,
                    mechanical_range: None,
                    mechanical_range_limit: None,
                    extra: Default::default(),
                });
                self.calibrating = false;
            }
            if self.enabling {
                self.sample.state = KnobRunState::Active;
                self.enabling = false;
            }
            Ok(self.sample.clone())
        }

        fn command(&mut self, op: KnobSimpleOp) -> Result<KnobTelemetry, String> {
            self.calls.push(op.as_str().into());
            if op == KnobSimpleOp::Save && self.save_rejected {
                let mut reply = self.sample.clone();
                reply.ok = false;
                reply.error = Some("save_failed".into());
                return Ok(reply);
            }
            if op == KnobSimpleOp::Enable {
                self.enabling = true;
                self.sample.state = KnobRunState::Offsets;
            }
            Ok(self.sample.clone())
        }

        fn calibrate(&mut self) -> Result<KnobTelemetry, String> {
            self.calls.push("calibrate".into());
            self.calibrating = true;
            self.sample.state = KnobRunState::Offsets;
            Ok(self.sample.clone())
        }

        fn on_phase(&mut self, phase: &str) {
            self.phases.push(phase.into());
        }

        fn sleep(&mut self, _duration: Duration) {}
    }

    #[test]
    fn startup_workflow_calibrates_saves_and_enables_or_stops_on_failure() {
        let mut base = parse_knob_telemetry(parse_json(V22_STATUS))
            .unwrap()
            .telemetry;
        base.state = KnobRunState::Idle;
        base.fault = "none".into();
        base.adc_sample_valid = Some(true);
        base.encoder_age_us = Some(100);
        base.sampling_restart_required = Some(false);
        base.calibration.valid = false;
        base.config.current_limit = 0.1;

        let timeouts = StartupTimeouts {
            ready: Duration::from_millis(50),
            calibrate: Duration::from_millis(50),
            enable: Duration::from_millis(50),
            poll_interval: Duration::ZERO,
        };

        let mut dev = MockStartup {
            sample: base.clone(),
            calibrating: false,
            enabling: false,
            calibration_fails: false,
            save_rejected: false,
            calls: Vec::new(),
            phases: Vec::new(),
        };
        let out = run_knob_startup(&mut dev, timeouts).unwrap();
        assert!(out.calibrated);
        assert!(!out.already_active);
        assert_eq!(out.sample.state, KnobRunState::Active);
        let writes: Vec<&str> = dev
            .calls
            .iter()
            .filter(|c| c.as_str() != "status")
            .map(String::as_str)
            .collect();
        assert_eq!(writes, vec!["calibrate", "save", "enable"]);

        // Calibration failure never saves or enables
        let mut failing = MockStartup {
            sample: base,
            calibrating: false,
            enabling: false,
            calibration_fails: true,
            save_rejected: false,
            calls: Vec::new(),
            phases: Vec::new(),
        };
        assert!(run_knob_startup(&mut failing, timeouts).is_err());
        assert!(!failing.calls.iter().any(|c| c == "save" || c == "enable"));
    }
}
