//! Pure ESP32-C3 OLED desktop pet model (64 × 32 monochrome PET1 format):
//! project validation, preset pixel rasterization, binary encoding, and CRC-32.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use specta::Type;

pub const PET_WIDTH: usize = 64;
pub const PET_HEIGHT: usize = 32;
pub const PET_FRAME_BYTES: usize = 256;
pub const PET_MAX_FRAMES: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PetAction {
    Idle,
    Blink,
    Happy,
    Eat,
    Sleep,
    Surprised,
    Sad,
    Dance,
}

impl PetAction {
    pub const ALL: [Self; 8] = [
        Self::Idle,
        Self::Blink,
        Self::Happy,
        Self::Eat,
        Self::Sleep,
        Self::Surprised,
        Self::Sad,
        Self::Dance,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Blink => "blink",
            Self::Happy => "happy",
            Self::Eat => "eat",
            Self::Sleep => "sleep",
            Self::Surprised => "surprised",
            Self::Sad => "sad",
            Self::Dance => "dance",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Idle => "待机",
            Self::Blink => "眨眼",
            Self::Happy => "开心",
            Self::Eat => "吃东西",
            Self::Sleep => "睡觉",
            Self::Surprised => "惊讶",
            Self::Sad => "委屈",
            Self::Dance => "跳舞",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PetAnimation {
    pub interval: u16,
    pub frames: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PetActions {
    pub idle: PetAnimation,
    pub blink: PetAnimation,
    pub happy: PetAnimation,
    pub eat: PetAnimation,
    pub sleep: PetAnimation,
    pub surprised: PetAnimation,
    pub sad: PetAnimation,
    pub dance: PetAnimation,
}

impl PetActions {
    pub fn get(&self, action: PetAction) -> &PetAnimation {
        match action {
            PetAction::Idle => &self.idle,
            PetAction::Blink => &self.blink,
            PetAction::Happy => &self.happy,
            PetAction::Eat => &self.eat,
            PetAction::Sleep => &self.sleep,
            PetAction::Surprised => &self.surprised,
            PetAction::Sad => &self.sad,
            PetAction::Dance => &self.dance,
        }
    }

    pub fn frame_count(&self) -> usize {
        PetAction::ALL
            .iter()
            .map(|action| self.get(*action).frames.len())
            .sum()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PetProject {
    pub format: String,
    pub name: String,
    pub width: u16,
    pub height: u16,
    pub actions: PetActions,
}

#[cfg(test)]
pub fn blank_pet_frame() -> String {
    "00".repeat(PET_FRAME_BYTES)
}

pub fn pet_frame_bytes(frame: &str) -> Result<[u8; PET_FRAME_BYTES], String> {
    if frame.len() != PET_FRAME_BYTES * 2 || !frame.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("像素帧必须包含 256 个字节。".into());
    }
    let mut bytes = [0u8; PET_FRAME_BYTES];
    for (index, slot) in bytes.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&frame[index * 2..index * 2 + 2], 16)
            .map_err(|_| "像素帧必须包含 256 个字节。".to_owned())?;
    }
    Ok(bytes)
}

pub fn pet_frame_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

#[cfg(test)]
pub fn pixel_on(bytes: &[u8; PET_FRAME_BYTES], x: usize, y: usize) -> bool {
    if x >= PET_WIDTH || y >= PET_HEIGHT {
        return false;
    }
    (bytes[y * 8 + (x >> 3)] & (0x80 >> (x & 7))) != 0
}

pub fn set_pet_pixel(bytes: &mut [u8; PET_FRAME_BYTES], x: i32, y: i32, on: bool) {
    if !(0..PET_WIDTH as i32).contains(&x) || !(0..PET_HEIGHT as i32).contains(&y) {
        return;
    }
    let ux = x as usize;
    let uy = y as usize;
    let offset = uy * 8 + (ux >> 3);
    let mask = 0x80_u8 >> (ux & 7);
    if on {
        bytes[offset] |= mask;
    } else {
        bytes[offset] &= !mask;
    }
}

/// Match JavaScript `Math.round(x)` (half towards +infinity) for bit-exact preset parity.
fn js_round(value: f64) -> i32 {
    (value + 0.5).floor() as i32
}

struct Canvas {
    bytes: [u8; PET_FRAME_BYTES],
    bob: f64,
}

impl Canvas {
    fn new(bob: f64) -> Self {
        Self {
            bytes: [0u8; PET_FRAME_BYTES],
            bob,
        }
    }

    fn pixel(&mut self, x: f64, y: f64, on: bool) {
        set_pet_pixel(&mut self.bytes, js_round(x), js_round(y + self.bob), on);
    }

    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, on: bool) {
        for yy in y..y + h {
            for xx in x..x + w {
                self.pixel(f64::from(xx), f64::from(yy), on);
            }
        }
    }

    fn line(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, on: bool) {
        let steps = (x1 - x0).abs().max((y1 - y0).abs()).max(1.0);
        let max_step = steps as i32;
        for i in 0..=max_step {
            let t = f64::from(i) / steps;
            self.pixel(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t, on);
        }
    }

    fn ellipse(&mut self, cx: f64, cy: f64, rx: f64, ry: f64, fill: bool, on: bool) {
        let y_start = (cy - ry).floor() as i32;
        let y_end = (cy + ry).floor() as i32;
        let x_start = (cx - rx).floor() as i32;
        let x_end = (cx + rx).floor() as i32;
        for y in y_start..=y_end {
            for x in x_start..=x_end {
                let d = ((f64::from(x) - cx) / rx).powi(2) + ((f64::from(y) - cy) / ry).powi(2);
                if d <= 1.0 && (fill || d >= 0.62) {
                    self.pixel(f64::from(x), f64::from(y), on);
                }
            }
        }
    }

    fn eyes(
        &mut self,
        left: i32,
        right: i32,
        y: i32,
        large: bool,
        action: PetAction,
        phase: usize,
    ) {
        let closed = action == PetAction::Sleep || (action == PetAction::Blink && phase % 2 == 1);
        let happy = matches!(action, PetAction::Happy | PetAction::Dance);
        for x in [left, right] {
            if closed {
                self.rect(
                    x - if large { 5 } else { 2 },
                    y + 1,
                    if large { 11 } else { 5 },
                    1,
                    true,
                );
            } else if happy {
                let dx = if large { 5.0 } else { 2.0 };
                let dy = if large { 3.0 } else { 1.0 };
                self.line(
                    f64::from(x) - dx,
                    f64::from(y) + 1.0,
                    f64::from(x),
                    f64::from(y) - dy,
                    true,
                );
                self.line(
                    f64::from(x),
                    f64::from(y) - dy,
                    f64::from(x) + dx,
                    f64::from(y) + 1.0,
                    true,
                );
            } else if action == PetAction::Sad {
                let dx = if large { 5.0 } else { 2.0 };
                self.line(
                    f64::from(x) - dx,
                    f64::from(y) - 2.0,
                    f64::from(x) + dx,
                    f64::from(y),
                    true,
                );
                self.ellipse(
                    f64::from(x),
                    f64::from(y + 3),
                    if large { 3.0 } else { 1.0 },
                    if large { 4.0 } else { 2.0 },
                    true,
                    true,
                );
            } else {
                let rx = if large { 7.0 } else { 2.0 };
                let ry = if action == PetAction::Surprised {
                    if large {
                        9.0
                    } else {
                        4.0
                    }
                } else if large {
                    8.0
                } else {
                    3.0
                };
                self.ellipse(f64::from(x), f64::from(y), rx, ry, true, true);
                if large {
                    self.rect(x + if phase % 2 == 1 { 1 } else { -2 }, y - 4, 3, 3, false);
                }
            }
        }
    }
}

fn preset_frame(style: u8, action: PetAction, phase: usize) -> String {
    let bob = if matches!(action, PetAction::Dance | PetAction::Happy) {
        if phase % 2 == 1 {
            -2.0
        } else {
            0.0
        }
    } else {
        0.0
    };
    let mut canvas = Canvas::new(bob);
    if style == 0 || style == 4 {
        canvas.eyes(20, 44, 15, true, action, phase);
        if action == PetAction::Eat {
            canvas.rect(28, 25, 8, if phase % 2 == 1 { 1 } else { 3 }, true);
            canvas.rect(52 - (phase as i32) * 3, 24, 3, 3, true);
        }
        if action == PetAction::Surprised {
            canvas.ellipse(32.0, 28.0, 2.0, 2.0, false, true);
        }
    } else {
        if style == 1 {
            canvas.line(19.0, 12.0, 18.0, 3.0, true);
            canvas.line(18.0, 3.0, 26.0, 9.0, true);
            canvas.line(38.0, 9.0, 45.0, 3.0, true);
            canvas.line(45.0, 3.0, 45.0, 13.0, true);
            canvas.ellipse(32.0, 18.0, 15.0, 11.0, false, true);
            canvas.line(45.0, 25.0, 51.0, 25.0, true);
            canvas.line(
                51.0,
                25.0,
                53.0,
                if phase % 2 == 1 { 18.0 } else { 22.0 },
                true,
            );
            for y in [19.0, 22.0] {
                canvas.line(12.0, y - 1.0, 21.0, y, true);
                canvas.line(43.0, y, 51.0, y - 1.0, true);
            }
        } else if style == 2 {
            canvas.ellipse(25.0, 9.0, 3.0, 8.0, false, true);
            canvas.ellipse(39.0, 9.0, 3.0, 8.0, false, true);
            canvas.ellipse(32.0, 22.0, 14.0, 9.0, false, true);
            canvas.rect(20, 29, 5, 2, true);
            canvas.rect(39, 29, 5, 2, true);
        } else {
            for x in 13..=51 {
                let top = 10
                    + js_round(((f64::from(x) - 32.0) / 19.0).powi(2) * 13.0)
                    + if phase % 2 == 1 {
                        js_round((f64::from(x) / 7.0).sin())
                    } else {
                        0
                    };
                canvas.pixel(f64::from(x), f64::from(top), true);
                canvas.pixel(
                    f64::from(x),
                    f64::from(29 + if x % 7 < 3 { -1 } else { 0 }),
                    true,
                );
                if x == 13 || x == 51 {
                    canvas.line(f64::from(x), f64::from(top), f64::from(x), 28.0, true);
                }
            }
            canvas.rect(35, 7, 2, 3, true);
            canvas.rect(37, 6, 3, 2, true);
        }
        let y = if style == 2 { 22 } else { 19 };
        canvas.eyes(26, 38, y, false, action, phase);
        if matches!(action, PetAction::Eat | PetAction::Surprised) {
            canvas.ellipse(
                32.0,
                f64::from(y + 5),
                2.0,
                if phase % 2 == 1 { 1.0 } else { 3.0 },
                false,
                true,
            );
        } else if action == PetAction::Sad {
            canvas.line(30.0, f64::from(y + 5), 32.0, f64::from(y + 3), true);
            canvas.line(32.0, f64::from(y + 3), 34.0, f64::from(y + 5), true);
        } else {
            canvas.line(29.0, f64::from(y + 4), 32.0, f64::from(y + 6), true);
            canvas.line(32.0, f64::from(y + 6), 35.0, f64::from(y + 4), true);
        }
        if action == PetAction::Eat {
            canvas.rect(47 - (phase as i32) * 3, 24, 4, 3, true);
            canvas.rect(48 - (phase as i32) * 3, 23, 2, 1, true);
        }
    }
    if action == PetAction::Sleep {
        canvas.line(53.0, 4.0, 58.0, 4.0, true);
        canvas.line(58.0, 4.0, 53.0, 9.0, true);
        canvas.line(53.0, 9.0, 58.0, 9.0, true);
    }
    if matches!(action, PetAction::Happy | PetAction::Dance) {
        let x = if phase % 2 == 1 { 7.0 } else { 56.0 };
        canvas.line(x - 2.0, 9.0, x + 2.0, 9.0, true);
        canvas.line(x, 7.0, x, 11.0, true);
    }
    pet_frame_hex(&canvas.bytes)
}

pub fn make_pet_preset(style: u8) -> Result<PetProject, String> {
    if style > 4 {
        return Err("桌宠样式编号须为 0–4。".into());
    }
    let name = match style {
        0 => "Orbit",
        1 => "Mochi",
        2 => "Bunbun",
        3 => "Pudding",
        _ => "MyPet",
    };
    let anim = |action: PetAction| PetAnimation {
        interval: match action {
            PetAction::Sleep => 700,
            PetAction::Blink => 140,
            PetAction::Idle => 550,
            _ => 220,
        },
        frames: vec![
            preset_frame(style, action, 0),
            preset_frame(style, action, 1),
        ],
    };
    Ok(PetProject {
        format: "wl1-pet-v1".into(),
        name: name.into(),
        width: PET_WIDTH as u16,
        height: PET_HEIGHT as u16,
        actions: PetActions {
            idle: anim(PetAction::Idle),
            blink: anim(PetAction::Blink),
            happy: anim(PetAction::Happy),
            eat: anim(PetAction::Eat),
            sleep: anim(PetAction::Sleep),
            surprised: anim(PetAction::Surprised),
            sad: anim(PetAction::Sad),
            dance: anim(PetAction::Dance),
        },
    })
}

#[cfg(test)]
pub fn new_pet_project() -> PetProject {
    let empty = || PetAnimation {
        interval: 250,
        frames: Vec::new(),
    };
    PetProject {
        format: "wl1-pet-v1".into(),
        name: "MyPet".into(),
        width: PET_WIDTH as u16,
        height: PET_HEIGHT as u16,
        actions: PetActions {
            idle: PetAnimation {
                interval: 250,
                frames: vec![blank_pet_frame()],
            },
            blink: empty(),
            happy: empty(),
            eat: empty(),
            sleep: empty(),
            surprised: empty(),
            sad: empty(),
            dance: empty(),
        },
    }
}

pub fn validate_pet_project_value(value: &Value) -> Result<PetProject, String> {
    let obj = value.as_object().ok_or("桌宠工程格式无效。")?;
    let format = obj.get("format").and_then(Value::as_str);
    let width = obj.get("width").and_then(Value::as_u64);
    let height = obj.get("height").and_then(Value::as_u64);
    if format != Some("wl1-pet-v1")
        || width != Some(PET_WIDTH as u64)
        || height != Some(PET_HEIGHT as u64)
    {
        return Err("请导入 64 × 32 的 wl1-pet-v1 工程。".into());
    }
    let name = obj
        .get("name")
        .and_then(Value::as_str)
        .filter(|s| {
            (1..=16).contains(&s.len())
                && s.bytes().all(|b| (0x20..=0x7e).contains(&b))
                && !s.trim().is_empty()
        })
        .ok_or("宠物名称需要 1–16 个英文、数字或 ASCII 符号。")?;
    let actions_obj = obj
        .get("actions")
        .and_then(Value::as_object)
        .ok_or("工程缺少动作数据。")?;

    let parse_anim = |action: PetAction| -> Result<PetAnimation, String> {
        let Some(anim) = actions_obj.get(action.key()).and_then(Value::as_object) else {
            return Err(format!(
                "{}需要 0–4 帧，帧间隔须为 80–1000 ms。",
                action.label()
            ));
        };
        let Some(frames_arr) = anim.get("frames").and_then(Value::as_array) else {
            return Err(format!(
                "{}需要 0–4 帧，帧间隔须为 80–1000 ms。",
                action.label()
            ));
        };
        let Some(interval_val) = anim.get("interval").and_then(Value::as_u64) else {
            return Err(format!(
                "{}需要 0–4 帧，帧间隔须为 80–1000 ms。",
                action.label()
            ));
        };
        if frames_arr.len() > 4 || !(80..=1000).contains(&interval_val) {
            return Err(format!(
                "{}需要 0–4 帧，帧间隔须为 80–1000 ms。",
                action.label()
            ));
        }
        if action == PetAction::Idle && frames_arr.is_empty() {
            return Err("待机动作至少需要 1 帧。".into());
        }
        let mut frames = Vec::with_capacity(frames_arr.len());
        for frame in frames_arr {
            let Some(text) = frame.as_str() else {
                return Err("像素帧数据无效，必须为 256 字节十六进制。".into());
            };
            if text.len() != PET_FRAME_BYTES * 2 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err("像素帧数据无效，必须为 256 字节十六进制。".into());
            }
            frames.push(text.to_ascii_lowercase());
        }
        Ok(PetAnimation {
            interval: interval_val as u16,
            frames,
        })
    };

    let actions = PetActions {
        idle: parse_anim(PetAction::Idle)?,
        blink: parse_anim(PetAction::Blink)?,
        happy: parse_anim(PetAction::Happy)?,
        eat: parse_anim(PetAction::Eat)?,
        sleep: parse_anim(PetAction::Sleep)?,
        surprised: parse_anim(PetAction::Surprised)?,
        sad: parse_anim(PetAction::Sad)?,
        dance: parse_anim(PetAction::Dance)?,
    };
    if actions.frame_count() > PET_MAX_FRAMES {
        return Err("全部动作合计最多 24 帧。".into());
    }
    Ok(PetProject {
        format: "wl1-pet-v1".into(),
        name: name.to_owned(),
        width: PET_WIDTH as u16,
        height: PET_HEIGHT as u16,
        actions,
    })
}

pub fn validate_pet_project(project: &PetProject) -> Result<PetProject, String> {
    let value = serde_json::to_value(project).map_err(|_| "桌宠工程格式无效。")?;
    validate_pet_project_value(&value)
}

pub fn encode_pet_package(input: &PetProject) -> Result<Vec<u8>, String> {
    let project = validate_pet_project(input)?;
    let total_frames = project.actions.frame_count();
    let mut bytes = vec![0u8; 64 + total_frames * PET_FRAME_BYTES];
    bytes[0..8].copy_from_slice(&[0x50, 0x45, 0x54, 0x31, 64, 32, 8, 0]);
    let name_bytes = project.name.as_bytes();
    bytes[8..8 + name_bytes.len()].copy_from_slice(name_bytes);
    let mut offset = 64;
    for (index, action) in PetAction::ALL.iter().enumerate() {
        let animation = project.actions.get(*action);
        bytes[24 + index] = animation.frames.len() as u8;
        bytes[32 + index * 2..34 + index * 2].copy_from_slice(&animation.interval.to_le_bytes());
        for frame in &animation.frames {
            let decoded = pet_frame_bytes(frame)?;
            bytes[offset..offset + PET_FRAME_BYTES].copy_from_slice(&decoded);
            offset += PET_FRAME_BYTES;
        }
    }
    Ok(bytes)
}

pub fn pet_crc32(bytes: &[u8]) -> String {
    let mut crc = 0xffff_ffff_u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ if crc & 1 != 0 { 0xedb8_8320 } else { 0 };
        }
    }
    format!("{:08x}", crc ^ 0xffff_ffff)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashSet;

    #[test]
    fn four_presets_produce_distinct_valid_16_frame_packages() {
        let mut first_frames = HashSet::new();
        for style in 0..4_u8 {
            let project = make_pet_preset(style).unwrap();
            assert_eq!(validate_pet_project(&project).unwrap(), project);
            assert_eq!(project.actions.frame_count(), 16);
            assert!(PetAction::ALL
                .iter()
                .all(|action| project.actions.get(*action).frames.len() == 2));
            assert_eq!(encode_pet_package(&project).unwrap().len(), 4160);
            first_frames.insert(project.actions.idle.frames[0].clone());
        }
        assert_eq!(first_frames.len(), 4);
    }

    #[test]
    fn row_major_msb_pixel_packing_round_trips() {
        let mut bytes = [0u8; PET_FRAME_BYTES];
        set_pet_pixel(&mut bytes, 0, 0, true);
        set_pet_pixel(&mut bytes, 7, 0, true);
        set_pet_pixel(&mut bytes, 63, 0, true);
        set_pet_pixel(&mut bytes, 0, 1, true);
        set_pet_pixel(&mut bytes, 63, 31, true);
        set_pet_pixel(&mut bytes, -1, 0, true);
        assert_eq!(bytes[0], 0x81);
        assert_eq!(bytes[7], 0x01);
        assert_eq!(bytes[8], 0x80);
        assert_eq!(bytes[255], 0x01);
        assert!(pixel_on(&bytes, 63, 31));
        set_pet_pixel(&mut bytes, 7, 0, false);
        assert_eq!(bytes[0], 0x80);
        assert_eq!(pet_frame_bytes(&pet_frame_hex(&bytes)).unwrap(), bytes);
    }

    #[test]
    fn encodes_exact_64_byte_header_action_order_and_le_intervals() {
        let mut project = new_pet_project();
        project.name = "1234567890abcdef".into();
        project.actions.idle.interval = 80;
        let mut frame = [0u8; PET_FRAME_BYTES];
        frame[0] = 128;
        frame[255] = 1;
        project.actions.idle.frames = vec![pet_frame_hex(&frame)];
        project.actions.eat = PetAnimation {
            interval: 1000,
            frames: vec!["ff".repeat(PET_FRAME_BYTES)],
        };
        let packet = encode_pet_package(&project).unwrap();
        assert_eq!(packet.len(), 64 + 2 * 256);
        assert_eq!(&packet[0..8], &[80, 69, 84, 49, 64, 32, 8, 0]);
        assert_eq!(&packet[8..24], b"1234567890abcdef");
        assert_eq!(&packet[24..32], &[1, 0, 0, 1, 0, 0, 0, 0]);
        assert_eq!(u16::from_le_bytes([packet[32], packet[33]]), 80);
        assert_eq!(u16::from_le_bytes([packet[38], packet[39]]), 1000);
        assert_eq!(&packet[48..64], &[0u8; 16]);
        assert_eq!(packet[64], 128);
        assert_eq!(packet[319], 1);
        assert!(packet[320..].iter().all(|&b| b == 255));
    }

    #[test]
    fn crc32_matches_standard_vectors() {
        assert_eq!(pet_crc32(b"123456789"), "cbf43926");
        assert_eq!(pet_crc32(&[]), "00000000");
    }

    #[test]
    fn enforces_24_frame_limit_and_validates_fields() {
        let mut project = new_pet_project();
        project.actions.idle.frames = vec![blank_pet_frame(); 3];
        project.actions.blink.frames = vec![blank_pet_frame(); 3];
        project.actions.happy.frames = vec![blank_pet_frame(); 3];
        project.actions.eat.frames = vec![blank_pet_frame(); 3];
        project.actions.sleep.frames = vec![blank_pet_frame(); 3];
        project.actions.surprised.frames = vec![blank_pet_frame(); 3];
        project.actions.sad.frames = vec![blank_pet_frame(); 3];
        project.actions.dance.frames = vec![blank_pet_frame(); 3];
        assert_eq!(encode_pet_package(&project).unwrap().len(), 6208);
        project.actions.idle.frames.push(blank_pet_frame());
        assert!(encode_pet_package(&project).unwrap_err().contains("24"));

        let valid = serde_json::to_value(new_pet_project()).unwrap();
        for bad in [
            json!(null),
            json!([]),
            json!({}),
            {
                let mut v = valid.clone();
                v["width"] = json!(128);
                v
            },
            {
                let mut v = valid.clone();
                v["height"] = json!(64);
                v
            },
            {
                let mut v = valid.clone();
                v["format"] = json!("other");
                v
            },
            {
                let mut v = valid.clone();
                v["actions"] = json!({});
                v
            },
        ] {
            assert!(validate_pet_project_value(&bad).is_err());
        }

        for bad_name in ["", " ", &"x".repeat(17), "猫咪", "bad\0name", "bad\nname"] {
            let mut v = valid.clone();
            v["name"] = json!(bad_name);
            assert!(validate_pet_project_value(&v).is_err());
        }
        let mut ok16 = valid.clone();
        ok16["name"] = json!("a".repeat(16));
        assert_eq!(validate_pet_project_value(&ok16).unwrap().name.len(), 16);

        let mut upper = valid.clone();
        upper["actions"]["idle"]["frames"] = json!(["AA".repeat(256)]);
        assert_eq!(
            validate_pet_project_value(&upper)
                .unwrap()
                .actions
                .idle
                .frames[0],
            "aa".repeat(256)
        );
    }
}
