//! Byte-level comparison between two MIFARE Classic / Ultralight card dumps.
//!
//! Capture timestamps, labels, and diagnostics are ignored; confirmed sector
//! keys replace raw masked trailer bytes so key changes are never hidden.

use std::collections::HashMap;

use serde::Serialize;
use specta::Type;

use crate::mifare::{CardDump, CardKind, DataUnit};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum ComparisonStatus {
    Equal,
    Different,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum ComparedUnitKind {
    Data,
    Trailer,
    Manufacturer,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ComparedField {
    pub label: String,
    pub a: Option<String>,
    pub b: Option<String>,
    pub status: ComparisonStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ComparedKeyField {
    pub sector: u8,
    pub label: String,
    pub a: Option<String>,
    pub b: Option<String>,
    pub status: ComparisonStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ComparedUnit {
    pub index: u16,
    pub sector: Option<u8>,
    pub kind: ComparedUnitKind,
    pub a: Vec<Option<String>>,
    pub b: Vec<Option<String>>,
    pub changed_offsets: Vec<u8>,
    pub unknown_offsets: Vec<u8>,
    pub status: ComparisonStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DumpComparison {
    pub compatible: bool,
    pub metadata: Vec<ComparedField>,
    pub units: Vec<ComparedUnit>,
    pub keys: Vec<ComparedKeyField>,
    pub equal_units: u32,
    pub different_units: u32,
    pub incomplete_units: u32,
    pub different_bytes: u32,
    pub status: ComparisonStatus,
}

fn compare_field(label: &str, a: Option<String>, b: Option<String>) -> ComparedField {
    let status = match (&a, &b) {
        (Some(left), Some(right)) if left == right => ComparisonStatus::Equal,
        (Some(_), Some(_)) => ComparisonStatus::Different,
        _ => ComparisonStatus::Unknown,
    };
    ComparedField {
        label: label.to_owned(),
        a,
        b,
        status,
    }
}

fn known_hex(value: Option<&str>, bytes: usize) -> Option<String> {
    let text = value?;
    if text.len() == bytes * 2 && text.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(text.to_ascii_uppercase())
    } else {
        None
    }
}

fn bytes_of(value: Option<&str>, size: usize) -> Vec<Option<String>> {
    (0..size)
        .map(|index| value.map(|hex| hex[index * 2..index * 2 + 2].to_owned()))
        .collect()
}

fn unit_count(dump: &CardDump) -> usize {
    match dump.kind {
        CardKind::Classic1K => 64,
        CardKind::Classic4K => 256,
        _ => dump
            .units
            .iter()
            .map(|unit| usize::from(unit.index) + 1)
            .max()
            .unwrap_or(0)
            .max(dump.units.len()),
    }
}

fn sector_of(index: usize) -> u8 {
    if index < 128 {
        (index / 4) as u8
    } else {
        (32 + (index - 128) / 16) as u8
    }
}

fn kind_name(kind: CardKind) -> &'static str {
    match kind {
        CardKind::Classic1K => "classic1k",
        CardKind::Classic4K => "classic4k",
        CardKind::Ultralight => "ultralight",
        CardKind::Iso14443_4 => "iso14443_4",
        CardKind::Unknown => "unknown",
    }
}

/// Use confirmed keys rather than raw, masked trailer bytes; unknown keys stay unknown.
fn comparison_bytes(
    dump: &CardDump,
    unit: Option<&DataUnit>,
    trailer: bool,
    sector: Option<u8>,
) -> Vec<Option<String>> {
    let unit_size = usize::from(dump.unit_size);
    let raw_hex = known_hex(unit.and_then(|u| u.data.as_deref()), unit_size);
    let raw = bytes_of(raw_hex.as_deref(), unit_size);
    if !trailer {
        return raw;
    }
    let keys = sector.and_then(|s| dump.sectors.iter().find(|entry| entry.index == s));
    let key_a_hex = known_hex(keys.and_then(|k| k.key_a.as_deref()), 6);
    let key_b_hex = known_hex(keys.and_then(|k| k.key_b.as_deref()), 6);
    let mut combined = Vec::with_capacity(16);
    combined.extend(bytes_of(key_a_hex.as_deref(), 6));
    combined.extend_from_slice(&raw[6..10]);
    combined.extend(bytes_of(key_b_hex.as_deref(), 6));
    combined
}

/// Compare recorded card contents by address; capture time and diagnostics are ignored.
pub fn compare_card_dumps(a: &CardDump, b: &CardDump) -> DumpComparison {
    let classic = a.kind.is_classic();
    let compatible = a.kind == b.kind
        && a.unit_size == b.unit_size
        && if classic {
            a.unit_size == 16
        } else {
            a.kind == CardKind::Ultralight && a.unit_size == 4
        };

    let metadata = vec![
        compare_field(
            "UID",
            Some(a.uid.to_ascii_uppercase()),
            Some(b.uid.to_ascii_uppercase()),
        ),
        compare_field(
            "ATQA",
            Some(a.atqa.to_ascii_uppercase()),
            Some(b.atqa.to_ascii_uppercase()),
        ),
        compare_field(
            "SAK",
            Some(format!("{:02X}", a.sak)),
            Some(format!("{:02X}", b.sak)),
        ),
        compare_field(
            "卡型",
            Some(kind_name(a.kind).to_owned()),
            Some(kind_name(b.kind).to_owned()),
        ),
        compare_field(
            "块 / 页字节数",
            Some(a.unit_size.to_string()),
            Some(b.unit_size.to_string()),
        ),
        compare_field(
            "记录地址数",
            Some(unit_count(a).to_string()),
            Some(unit_count(b).to_string()),
        ),
    ];

    let mut units = Vec::new();
    let mut keys = Vec::new();

    if compatible {
        let a_units: HashMap<u16, &DataUnit> = a.units.iter().map(|u| (u.index, u)).collect();
        let b_units: HashMap<u16, &DataUnit> = b.units.iter().map(|u| (u.index, u)).collect();
        let count = unit_count(a).max(unit_count(b));

        for index in 0..count {
            let sector = classic.then(|| sector_of(index));
            let trailer = classic
                && if index < 128 {
                    index % 4 == 3
                } else {
                    index % 16 == 15
                };
            let idx_u16 = index as u16;
            let left = comparison_bytes(a, a_units.get(&idx_u16).copied(), trailer, sector);
            let right = comparison_bytes(b, b_units.get(&idx_u16).copied(), trailer, sector);
            let mut changed_offsets = Vec::new();
            let mut unknown_offsets = Vec::new();
            for offset in 0..usize::from(a.unit_size) {
                match (&left[offset], &right[offset]) {
                    (Some(l), Some(r)) if l == r => {}
                    (Some(_), Some(_)) => changed_offsets.push(offset as u8),
                    _ => unknown_offsets.push(offset as u8),
                }
            }
            let kind = if trailer {
                ComparedUnitKind::Trailer
            } else if (classic && index == 0) || (!classic && index < 3) {
                ComparedUnitKind::Manufacturer
            } else {
                ComparedUnitKind::Data
            };
            let status = if !changed_offsets.is_empty() {
                ComparisonStatus::Different
            } else if !unknown_offsets.is_empty() {
                ComparisonStatus::Unknown
            } else {
                ComparisonStatus::Equal
            };
            units.push(ComparedUnit {
                index: idx_u16,
                sector,
                kind,
                a: left,
                b: right,
                changed_offsets,
                unknown_offsets,
                status,
            });
        }

        let sector_count: u8 = match a.kind {
            CardKind::Classic1K => 16,
            CardKind::Classic4K => 40,
            _ => 0,
        };
        for sector in 0..sector_count {
            let left = a.sectors.iter().find(|entry| entry.index == sector);
            let right = b.sectors.iter().find(|entry| entry.index == sector);
            let key_a = compare_field(
                "Key A",
                known_hex(left.and_then(|s| s.key_a.as_deref()), 6),
                known_hex(right.and_then(|s| s.key_a.as_deref()), 6),
            );
            keys.push(ComparedKeyField {
                sector,
                label: key_a.label,
                a: key_a.a,
                b: key_a.b,
                status: key_a.status,
            });
            let key_b = compare_field(
                "Key B",
                known_hex(left.and_then(|s| s.key_b.as_deref()), 6),
                known_hex(right.and_then(|s| s.key_b.as_deref()), 6),
            );
            keys.push(ComparedKeyField {
                sector,
                label: key_b.label,
                a: key_b.a,
                b: key_b.b,
                status: key_b.status,
            });
        }
    }

    let equal_units = units
        .iter()
        .filter(|unit| unit.status == ComparisonStatus::Equal)
        .count() as u32;
    let different_units = units
        .iter()
        .filter(|unit| unit.status == ComparisonStatus::Different)
        .count() as u32;
    let incomplete_units = units
        .iter()
        .filter(|unit| !unit.unknown_offsets.is_empty())
        .count() as u32;
    let different_bytes = units
        .iter()
        .map(|unit| unit.changed_offsets.len() as u32)
        .sum();
    let different = metadata
        .iter()
        .any(|field| field.status == ComparisonStatus::Different)
        || different_units > 0;
    let status = if different {
        ComparisonStatus::Different
    } else if !compatible || units.is_empty() || incomplete_units > 0 {
        ComparisonStatus::Unknown
    } else {
        ComparisonStatus::Equal
    };

    DumpComparison {
        compatible,
        metadata,
        units,
        keys,
        equal_units,
        different_units,
        incomplete_units,
        different_bytes,
        status,
    }
}

#[tauri::command]
pub fn nfc_compare_dumps(a: CardDump, b: CardDump) -> DumpComparison {
    compare_card_dumps(&a, &b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mifare::{KeySource, SectorDump};

    fn classic(kind: CardKind) -> CardDump {
        let (sector_count, unit_len) = match kind {
            CardKind::Classic1K => (16_u8, 64_u16),
            CardKind::Classic4K => (40_u8, 256_u16),
            _ => unreachable!(),
        };
        let units = (0..unit_len)
            .map(|index| {
                let sector = if index < 128 {
                    (index / 4) as u8
                } else {
                    (32 + (index - 128) / 16) as u8
                };
                let is_trailer = if index < 128 {
                    index % 4 == 3
                } else {
                    index % 16 == 15
                };
                DataUnit {
                    index,
                    sector,
                    is_manufacturer: index == 0,
                    is_trailer,
                    data: Some(if is_trailer {
                        "000000000000FF078000000000000000".into()
                    } else {
                        "00".repeat(16)
                    }),
                    error: None,
                }
            })
            .collect();
        let sectors = (0..sector_count)
            .map(|index| {
                let first_block = if index < 32 {
                    u16::from(index) * 4
                } else {
                    128 + u16::from(index - 32) * 16
                };
                let block_count = if index < 32 { 4 } else { 16 };
                SectorDump {
                    index,
                    first_block,
                    block_count,
                    trailer_block: first_block + u16::from(block_count) - 1,
                    key_a: Some("A0A1A2A3A4A5".into()),
                    key_b: Some("FFFFFFFFFFFF".into()),
                    key_source: KeySource::Dictionary,
                    resolved: true,
                    access_summary: None,
                    message: None,
                }
            })
            .collect();
        CardDump {
            uid: "11223344".into(),
            atqa: "0400".into(),
            sak: if kind == CardKind::Classic1K { 8 } else { 24 },
            kind,
            label: kind_name(kind).into(),
            unit_size: 16,
            read_at: 1000,
            duration_ms: 10,
            unresolved_sectors: 0,
            warnings: Vec::new(),
            units,
            sectors,
        }
    }

    fn type2(pages: u16) -> CardDump {
        let mut dump = classic(CardKind::Classic1K);
        dump.uid = "04112233445566".into();
        dump.sak = 0;
        dump.kind = CardKind::Ultralight;
        dump.unit_size = 4;
        dump.sectors.clear();
        dump.units = (0..pages)
            .map(|index| DataUnit {
                index,
                sector: 0,
                is_manufacturer: index < 3,
                is_trailer: false,
                data: Some("00000000".into()),
                error: None,
            })
            .collect();
        dump
    }

    fn change_byte(dump: &mut CardDump, index: u16, offset: usize, byte: &str) {
        let unit = dump
            .units
            .iter_mut()
            .find(|u| u.index == index)
            .expect("missing test unit");
        let data = unit.data.as_mut().expect("missing test data");
        data.replace_range(offset * 2..offset * 2 + 2, byte);
    }

    #[test]
    fn ignores_read_timestamps_labels_and_diagnostics() {
        let a = classic(CardKind::Classic1K);
        let mut b: CardDump = serde_json::from_str(&serde_json::to_string(&a).unwrap()).unwrap();
        b.read_at = 2000;
        b.duration_ms = 999;
        b.label = "another display name".into();
        b.warnings = vec!["capture warning".into()];
        b.sectors[0].key_source = KeySource::Manual;
        let result = compare_card_dumps(&a, &b);
        assert_eq!(result.status, ComparisonStatus::Equal);
        assert_eq!(result.equal_units, 64);
        assert_eq!(result.keys.len(), 32);
    }

    #[test]
    fn matches_by_address_independently_of_order_or_hex_case() {
        let a = classic(CardKind::Classic1K);
        let mut b = a.clone();
        b.units.reverse();
        b.sectors.reverse();
        for unit in &mut b.units {
            unit.data = unit.data.as_ref().map(|d| d.to_ascii_lowercase());
        }
        for sector in &mut b.sectors {
            sector.key_a = sector.key_a.as_ref().map(|k| k.to_ascii_lowercase());
            sector.key_b = sector.key_b.as_ref().map(|k| k.to_ascii_lowercase());
        }
        assert_eq!(compare_card_dumps(&a, &b).status, ComparisonStatus::Equal);
    }

    #[test]
    fn locates_individual_byte_changes_and_identity_only_differences() {
        let a = classic(CardKind::Classic1K);
        let mut b = classic(CardKind::Classic1K);
        b.uid = "55667788".into();
        let identity_only = compare_card_dumps(&a, &b);
        assert_eq!(identity_only.equal_units, 64);
        assert_eq!(identity_only.different_units, 0);
        assert_eq!(identity_only.status, ComparisonStatus::Different);

        change_byte(&mut b, 5, 7, "AA");
        let result = compare_card_dumps(&a, &b);
        assert_eq!(result.status, ComparisonStatus::Different);
        assert_eq!(result.metadata[0].status, ComparisonStatus::Different);
        assert_eq!(result.different_units, 1);
        assert_eq!(result.different_bytes, 1);
        assert_eq!(result.units[5].changed_offsets, vec![7]);
    }

    #[test]
    fn rejects_incompatible_card_types_or_block_sizes() {
        let result = compare_card_dumps(&classic(CardKind::Classic1K), &type2(16));
        assert!(!result.compatible);
        assert!(result.units.is_empty());
        assert!(result.keys.is_empty());
        assert_eq!(result.status, ComparisonStatus::Different);
        assert!(
            !compare_card_dumps(&classic(CardKind::Classic1K), &classic(CardKind::Classic4K))
                .compatible
        );
    }

    #[test]
    fn uses_confirmed_keys_and_detects_key_and_access_bit_changes() {
        let a = classic(CardKind::Classic1K);
        let mut b = classic(CardKind::Classic1K);
        b.units[3].data = Some("A0A1A2A3A4A5FF078000FFFFFFFFFFFF".into());
        let same = compare_card_dumps(&a, &b);
        assert_eq!(same.status, ComparisonStatus::Equal);
        let key_a: String = same.units[3].a[..6]
            .iter()
            .map(|o| o.as_deref().unwrap())
            .collect();
        let key_b: String = same.units[3].a[10..]
            .iter()
            .map(|o| o.as_deref().unwrap())
            .collect();
        assert_eq!(key_a, "A0A1A2A3A4A5");
        assert_eq!(key_b, "FFFFFFFFFFFF");

        let mut b = classic(CardKind::Classic1K);
        b.sectors[0].key_a = Some("B0A1A2A3A4A5".into());
        b.sectors[0].key_b = Some("FEFFFFFFFFFF".into());
        let changed = compare_card_dumps(&a, &b);
        assert_eq!(changed.different_bytes, 2);
        assert_eq!(changed.units[3].changed_offsets, vec![0, 10]);
        assert_eq!(
            changed
                .keys
                .iter()
                .filter(|k| k.status == ComparisonStatus::Different)
                .count(),
            2
        );

        let mut b = classic(CardKind::Classic1K);
        change_byte(&mut b, 3, 7, "08");
        change_byte(&mut b, 3, 9, "80");
        let access = compare_card_dumps(&a, &b);
        assert_eq!(access.units[3].changed_offsets, vec![7, 9]);
        assert!(access
            .keys
            .iter()
            .all(|k| k.status == ComparisonStatus::Equal));
    }

    #[test]
    fn handles_missing_keys_zero_keys_and_absent_blocks() {
        let mut a = classic(CardKind::Classic1K);
        let mut b = classic(CardKind::Classic1K);
        a.sectors[0].key_a = None;
        b.sectors[0].key_a = None;
        b.sectors[0].key_b = None;
        let result = compare_card_dumps(&a, &b);
        assert_eq!(result.status, ComparisonStatus::Unknown);
        assert_eq!(result.equal_units, 63);
        assert_eq!(result.incomplete_units, 1);
        assert_eq!(result.units[3].unknown_offsets.len(), 12);
        assert_eq!(
            result
                .keys
                .iter()
                .filter(|k| k.status == ComparisonStatus::Unknown)
                .count(),
            2
        );

        let mut a = classic(CardKind::Classic1K);
        let mut b = classic(CardKind::Classic1K);
        a.sectors[0].key_a = Some("000000000000".into());
        b.sectors[0].key_a = Some("000000000000".into());
        assert_eq!(compare_card_dumps(&a, &b).status, ComparisonStatus::Equal);

        let mut a = classic(CardKind::Classic1K);
        let mut b = classic(CardKind::Classic1K);
        a.units[1].data = None;
        b.units[1].data = None;
        b.units.retain(|u| u.index != 6);
        let absent = compare_card_dumps(&a, &b);
        assert_eq!(absent.units.len(), 64);
        assert_eq!(absent.incomplete_units, 2);
        assert_eq!(absent.equal_units, 62);
        assert_eq!(absent.status, ComparisonStatus::Unknown);
        assert!(absent.units[6].b.iter().all(Option::is_none));

        let a = classic(CardKind::Classic1K);
        let mut b = classic(CardKind::Classic1K);
        b.sectors[0].key_a = None;
        change_byte(&mut b, 3, 9, "42");
        let mixed = compare_card_dumps(&a, &b);
        assert_eq!(mixed.status, ComparisonStatus::Different);
        assert_eq!(mixed.different_units, 1);
        assert_eq!(mixed.incomplete_units, 1);
        assert_eq!(mixed.units[3].unknown_offsets.len(), 6);
        assert_eq!(mixed.units[3].changed_offsets, vec![9]);
    }

    #[test]
    fn handles_classic4k_type2_and_empty_captures() {
        let a = classic(CardKind::Classic4K);
        let mut b = classic(CardKind::Classic4K);
        b.sectors[32].key_a = Some("B0A1A2A3A4A5".into());
        change_byte(&mut b, 131, 0, "42");
        let res4k = compare_card_dumps(&a, &b);
        assert_eq!(res4k.units[131].kind, ComparedUnitKind::Data);
        assert_eq!(res4k.units[143].kind, ComparedUnitKind::Trailer);
        assert_eq!(res4k.units[143].sector, Some(32));
        assert_eq!(res4k.units[143].changed_offsets, vec![0]);
        assert_eq!(res4k.units[255].sector, Some(39));
        assert_eq!(res4k.keys.len(), 80);
        assert_eq!(res4k.different_units, 2);

        let a = type2(16);
        let mut b = type2(45);
        change_byte(&mut b, 5, 3, "AB");
        let res_t2 = compare_card_dumps(&a, &b);
        assert!(res_t2.compatible);
        assert_eq!(res_t2.units.len(), 45);
        assert!(res_t2.keys.is_empty());
        assert_eq!(res_t2.units[2].kind, ComparedUnitKind::Manufacturer);
        assert_eq!(res_t2.units[5].changed_offsets, vec![3]);
        assert_eq!(res_t2.incomplete_units, 29);
        assert_eq!(
            res_t2
                .metadata
                .iter()
                .find(|f| f.label == "记录地址数")
                .unwrap()
                .status,
            ComparisonStatus::Different
        );

        let mut unsupported = classic(CardKind::Classic1K);
        unsupported.kind = CardKind::Unknown;
        unsupported.units.clear();
        unsupported.sectors.clear();
        assert_eq!(
            compare_card_dumps(&unsupported, &unsupported).status,
            ComparisonStatus::Unknown
        );
        assert_eq!(
            compare_card_dumps(&type2(0), &type2(0)).status,
            ComparisonStatus::Unknown
        );
    }
}
