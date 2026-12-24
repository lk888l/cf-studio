//! Register-based STM32 discovery. A device ID identifies a die family, not its
//! package marking. Capacity selects an existing, compatible Flash algorithm.
use crate::firmware_image::{sha256, Chip};
use probe_rs::config::{Registry, Target};

const F411_PROGRAM_PAGE_SIZE: u32 = 16 * 1024;
const F411_ALGORITHM_SHA256: &str =
    "c7fdcc093641822f8b2232a77e846907dea1959c262e411eb36b143103ec3752";

#[derive(Clone, Debug)]
pub struct ResolvedTarget {
    pub name: &'static str,
    pub target: &'static str,
    pub device_id: u32,
    pub flash_size: usize,
    pub size_register: u64,
    pub uid_register: u64,
}

impl ResolvedTarget {
    pub fn fixed(chip: Chip) -> Self {
        Self {
            name: chip.name(),
            target: chip.target(),
            device_id: chip.device_id(),
            flash_size: chip.size(),
            size_register: chip.size_register(),
            uid_register: chip.uid_register(),
        }
    }

    pub fn probe_target(&self) -> Result<Target, String> {
        let mut target = Registry::from_builtin_families()
            .get_target_by_name(self.target)
            .map_err(|error| format!("无法加载内置芯片配置: {error}"))?;
        if self.device_id == 0x431 && self.flash_size == 512 * 1024 {
            for algorithm in &mut target.flash_algorithms {
                // This pinned F4 ProgramPage loops over the supplied length in
                // 32-bit words; 1 KiB is a host buffer size, not a hardware page.
                // 16 KiB fits twice in F411CE RAM and divides every erase sector.
                // Unknown/replaced algorithms retain their original settings.
                if algorithm.name == "stm32f4xx_1024"
                    && algorithm.flash_properties.page_size == 1024
                    && sha256(&algorithm.instructions) == F411_ALGORITHM_SHA256
                {
                    algorithm.flash_properties.program_page_timeout = algorithm
                        .flash_properties
                        .program_page_timeout
                        .saturating_mul(F411_PROGRAM_PAGE_SIZE / 1024);
                    algorithm.flash_properties.page_size = F411_PROGRAM_PAGE_SIZE;
                }
            }
        }
        Ok(target)
    }
}

// Only single-layout main Flash configurations are selectable here. Device
// IDs, signature registers and the source references are in docs/programmer.md.
// Never take an algorithm, a capacity override or register addresses from IPC.
#[derive(Clone, Copy)]
struct Signature {
    core_part: u32,
    size_register: u64,
    uid_register: u64,
}

const F0: Signature = Signature {
    core_part: 0xc20,
    ..F3
};
const F1: Signature = Signature {
    core_part: 0xc23,
    size_register: 0x1fff_f7e0,
    uid_register: 0x1fff_f7e8,
};
const F2: Signature = Signature {
    core_part: 0xc23,
    ..F4
};
const F3: Signature = Signature {
    core_part: 0xc24,
    size_register: 0x1fff_f7cc,
    uid_register: 0x1fff_f7ac,
};
const F4: Signature = Signature {
    core_part: 0xc24,
    size_register: 0x1fff_7a22,
    uid_register: 0x1fff_7a10,
};
const F72: Signature = Signature {
    core_part: 0xc27,
    size_register: 0x1ff0_7a22,
    uid_register: 0x1ff0_7a10,
};
const F74: Signature = Signature {
    core_part: 0xc27,
    size_register: 0x1ff0_f442,
    uid_register: 0x1ff0_f420,
};
const G0: Signature = Signature {
    core_part: 0xc60,
    ..G4_L4
};
const G4_L4: Signature = Signature {
    core_part: 0xc24,
    size_register: 0x1fff_75e0,
    uid_register: 0x1fff_7590,
};

struct Family {
    device_id: u32,
    name: &'static str,
    signature: Signature,
    variants: &'static [(u16, &'static str)],
}

const fn family(
    device_id: u32,
    name: &'static str,
    signature: Signature,
    variants: &'static [(u16, &'static str)],
) -> Family {
    Family {
        device_id,
        name,
        signature,
        variants,
    }
}

#[rustfmt::skip]
const FAMILIES: &[Family] = &[
    family(0x444, "STM32F031/038", F0, &[(16, "STM32F031C4Tx"), (32, "STM32F031C6Tx")]),
    family(0x445, "STM32F042/048", F0, &[(16, "STM32F042C4Tx"), (32, "STM32F042C6Tx")]),
    family(0x440, "STM32F051/058", F0, &[(16, "STM32F051C4Tx"), (32, "STM32F051C6Tx"), (64, "STM32F051C8Tx")]),
    family(0x448, "STM32F071/072/078", F0, &[(64, "STM32F072C8Tx"), (128, "STM32F072CBTx")]),
    family(0x442, "STM32F091/098", F0, &[(128, "STM32F091CBUx"), (256, "STM32F091CCTx")]),
    family(0x420, "STM32F100", F1, &[(16, "STM32F100C4Tx"), (32, "STM32F100C6Tx"), (64, "STM32F100C8Tx"), (128, "STM32F100CBTx")]),
    family(0x428, "STM32F100", F1, &[(256, "STM32F100RCTx"), (384, "STM32F100RDTx"), (512, "STM32F100RETx")]),
    family(0x412, "STM32F101/102/103", F1, &[(16, "STM32F101C4Tx"), (32, "STM32F101C6Tx")]),
    family(0x410, "STM32F101/102/103", F1, &[(64, "STM32F103C8Tx"), (128, "STM32F103CBTx")]),
    family(0x414, "STM32F101/103", F1, &[(256, "STM32F101RCTx"), (384, "STM32F101RDTx"), (512, "STM32F101RETx")]),
    family(0x418, "STM32F105/107", F1, &[(64, "STM32F105R8Tx"), (128, "STM32F105RBTx"), (256, "STM32F105RCTx")]),
    family(0x411, "STM32F205/207/215/217", F2, &[(128, "STM32F205RBTx"), (256, "STM32F205RCTx"), (512, "STM32F205RETx"), (768, "STM32F205RFTx"), (1024, "STM32F205RGTx")]),
    family(0x439, "STM32F302/318", F3, &[(32, "STM32F302C6Tx"), (64, "STM32F302C8Tx")]),
    family(0x422, "STM32F302/303/358", F3, &[(128, "STM32F302CBTx"), (256, "STM32F302CCTx")]),
    family(0x446, "STM32F302/303/398", F3, &[(384, "STM32F302RDTx"), (512, "STM32F302RETx")]),
    family(0x438, "STM32F303/328/334", F3, &[(16, "STM32F334C4Tx"), (32, "STM32F334C6Tx"), (64, "STM32F334C8Tx")]),
    family(0x432, "STM32F373/378", F3, &[(64, "STM32F373C8Tx"), (128, "STM32F373CBTx"), (256, "STM32F373CCTx")]),
    family(0x423, "STM32F401", F4, &[(128, "STM32F401CBUx"), (256, "STM32F401CCUx")]),
    family(0x433, "STM32F401", F4, &[(384, "STM32F401CDUx"), (512, "STM32F401CEUx")]),
    family(0x413, "STM32F405/407/415/417", F4, &[(512, "STM32F407VETx"), (1024, "STM32F407VGTx")]),
    family(0x458, "STM32F410", F4, &[(64, "STM32F410C8Tx"), (128, "STM32F410CBTx")]),
    family(0x431, "STM32F411", F4, &[(256, "STM32F411CCUx"), (512, "STM32F411CEUx")]),
    family(0x441, "STM32F412", F4, &[(512, "STM32F412CEUx"), (1024, "STM32F412CGUx")]),
    family(0x463, "STM32F413/423", F4, &[(1024, "STM32F413CGUx"), (1536, "STM32F413CHUx")]),
    family(0x421, "STM32F446", F4, &[(256, "STM32F446RCTx"), (512, "STM32F446RETx")]),
    family(0x452, "STM32F72x/73x", F72, &[(256, "STM32F722RCTx"), (512, "STM32F722RETx")]),
    family(0x449, "STM32F74x/75x", F74, &[(512, "STM32F746VETx"), (1024, "STM32F746VGTx")]),
    family(0x466, "STM32G030/031/041", G0, &[(16, "STM32G031C4Tx"), (32, "STM32G031C6Tx"), (64, "STM32G031C8Tx")]),
    family(0x456, "STM32G050/051/061", G0, &[(32, "STM32G051C6Tx"), (64, "STM32G051C8Tx")]),
    family(0x460, "STM32G070/071/081", G0, &[(64, "STM32G071C8Tx"), (128, "STM32G071CBTx")]),
    family(0x468, "STM32G431/441", G4_L4, &[(32, "STM32G431C6Ux"), (64, "STM32G431C8Ux"), (128, "STM32G431CBUx")]),
    family(0x479, "STM32G491/4A1", G4_L4, &[(256, "STM32G491CCTx"), (512, "STM32G491CETx")]),
    family(0x464, "STM32L41x/42x", G4_L4, &[(64, "STM32L412C8Tx"), (128, "STM32L412CBTx")]),
    family(0x435, "STM32L43x/44x", G4_L4, &[(128, "STM32L431CBTx"), (256, "STM32L431CCTx")]),
    family(0x462, "STM32L45x/46x", G4_L4, &[(256, "STM32L451CCUx"), (512, "STM32L451CETx")]),
];

#[derive(serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct FirmwareFamily {
    name: &'static str,
    device_id: u32,
    capacities_kib: Vec<u16>,
}

#[tauri::command]
pub fn firmware_target_families() -> Vec<FirmwareFamily> {
    FAMILIES
        .iter()
        .map(|family| FirmwareFamily {
            name: family.name,
            device_id: family.device_id,
            capacities_kib: family.variants.iter().map(|&(size, _)| size).collect(),
        })
        .collect()
}

fn lookup(idcode: u32) -> Result<&'static Family, String> {
    let id = idcode & 0xfff;
    FAMILIES
        .iter()
        .find(|f| f.device_id == id)
        .ok_or_else(|| format!("尚未支持器件 ID {id:#05X}，已停止操作。请核对芯片与支持列表。"))
}

/// Select the DBGMCU address by core before accessing any vendor registers.
/// Probing both addresses speculatively can fault the debug port.
pub fn read_identity<E: std::error::Error>(
    mut read_word: impl FnMut(u64) -> Result<u32, E>,
) -> Result<(u32, u64), String> {
    let cpuid = read_word(0xe000_ed00).map_err(|e| format!("无法读取 Cortex-M 内核标识: {e}"))?;
    let address = match (cpuid >> 24, (cpuid >> 4) & 0xfff) {
        (0x41, 0xc20 | 0xc60) => 0x4001_5800,         // Cortex-M0 / M0+
        (0x41, 0xc23 | 0xc24 | 0xc27) => 0xe004_2000, // Cortex-M3 / M4 / M7
        _ => return Err(format!("尚未支持内核标识 {cpuid:#010X}，已停止操作")),
    };
    let id = read_word(address).map_err(|e| format!("无法读取芯片器件 ID: {e}"))?;
    Ok((id, size_register(id, cpuid)?))
}

fn size_register(idcode: u32, cpuid: u32) -> Result<u64, String> {
    let family = lookup(idcode)?;
    // Some early Cortex-M4 F4 dies return the F2 ID (0x411). Do not guess.
    if cpuid >> 24 != 0x41 || (cpuid >> 4) & 0xfff != family.signature.core_part {
        return Err(format!(
            "器件 ID {:#05X} 与内核标识 {cpuid:#010X} 不匹配，已停止操作",
            family.device_id
        ));
    }
    Ok(family.signature.size_register)
}

pub fn resolve(idcode: u32, size_kib: u16) -> Result<ResolvedTarget, String> {
    let family = lookup(idcode)?;
    let device_id = family.device_id;
    let &(_, target) = family.variants.iter().find(|(size, _)| *size == size_kib).ok_or_else(|| format!(
        "器件 ID {device_id:#05X} 的容量寄存器报告 {size_kib} KiB，未找到匹配的 Flash 算法。请检查供电、读保护及芯片资料。"
    ))?;
    Ok(ResolvedTarget {
        name: family.name,
        target,
        device_id,
        flash_size: usize::from(size_kib) * 1024,
        size_register: family.signature.size_register,
        uid_register: family.signature.uid_register,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_rs::config::MemoryRegion;
    use probe_rs::flashing::FlashAlgorithm;

    #[test]
    fn f411_bulk_buffers_fit_ram_and_preserve_flash_layout() {
        let resolved = ResolvedTarget::fixed(Chip::Stm32f411ceu);
        let target = resolved.probe_target().unwrap();
        let builtin = Registry::from_builtin_families()
            .get_target_by_name(resolved.target)
            .unwrap();
        assert_eq!(target.memory_map, builtin.memory_map);
        for (algorithm, original) in target
            .flash_algorithms
            .iter()
            .zip(&builtin.flash_algorithms)
        {
            if algorithm.name != "stm32f4xx_1024" {
                assert_eq!(
                    algorithm, original,
                    "OTP and other algorithms must be unchanged"
                );
                continue;
            }
            assert_eq!(algorithm.flash_properties.page_size, 16 * 1024);
            assert_eq!(algorithm.flash_properties.program_page_timeout, 1600);
            let mut restored = algorithm.clone();
            restored.flash_properties.page_size = original.flash_properties.page_size;
            restored.flash_properties.program_page_timeout =
                original.flash_properties.program_page_timeout;
            assert_eq!(
                restored, *original,
                "code, sectors and addresses must be unchanged"
            );
            let assembled = FlashAlgorithm::assemble_from_raw_with_core(
                algorithm,
                &target.cores[0].name,
                &target,
            )
            .unwrap();
            assert_eq!(assembled.page_buffers.len(), 2);
            for address in &assembled.page_buffers {
                assert!(target.memory_map.iter().any(|region| matches!(
                    region,
                    MemoryRegion::Ram(ram) if *address >= ram.range.start
                        && address + u64::from(F411_PROGRAM_PAGE_SIZE) <= ram.range.end
                )));
            }
            for sector in assembled.iter_sectors() {
                assert_eq!(sector.base_address % u64::from(F411_PROGRAM_PAGE_SIZE), 0);
                assert_eq!(sector.size % u64::from(F411_PROGRAM_PAGE_SIZE), 0);
            }
            let final_page = assembled.page_info(0x0807_ffff).unwrap();
            assert_eq!(
                final_page.base_address + u64::from(final_page.size),
                0x0808_0000
            );
        }
    }

    #[test]
    fn gamebox_application_ends_on_an_f1_erase_and_program_boundary() {
        use crate::firmware_image::FLASH_START;

        let chip = Chip::Stm32f103c8t6;
        let target = ResolvedTarget::fixed(chip).probe_target().unwrap();
        let raw = target
            .flash_algorithms
            .iter()
            .find(|algo| algo.name == "stm32f10x_128")
            .unwrap();
        let algo = FlashAlgorithm::assemble_from_raw_with_core(raw, &target.cores[0].name, &target)
            .unwrap();
        let settings_start = FLASH_START + chip.program_size() as u64;
        let sector = algo.sector_info(settings_start - 1).unwrap();
        let page = algo.page_info(settings_start - 1).unwrap();
        assert_eq!(sector.size, 1024);
        assert_eq!(sector.base_address + sector.size, settings_start);
        assert_eq!(page.size, 1024);
        assert_eq!(page.base_address + u64::from(page.size), settings_start);
    }

    #[test]
    fn other_capacities_and_families_keep_the_builtin_algorithms() {
        let registry = Registry::from_builtin_families();
        for (id, size) in [
            (0x410, 64),
            (0x410, 128),
            (0x431, 256),
            (0x468, 32),
            (0x468, 64),
            (0x468, 128),
        ] {
            let resolved = resolve(id, size).unwrap();
            let target = resolved.probe_target().unwrap();
            let builtin = registry.get_target_by_name(resolved.target).unwrap();
            assert_eq!(target.memory_map, builtin.memory_map);
            assert_eq!(target.flash_algorithms, builtin.flash_algorithms);
        }
    }

    #[test]
    fn f1_reported_capacity_selects_the_algorithm_without_guessing_package() {
        let small = resolve(0x2003_0410, 64).unwrap();
        let large = resolve(0x2003_0410, 128).unwrap();
        assert_eq!(small.name, large.name);
        assert_eq!(small.flash_size, 64 * 1024);
        assert_eq!(small.target, "STM32F103C8Tx");
        assert_eq!(large.flash_size, 128 * 1024);
        assert_eq!(large.target, "STM32F103CBTx");
        for size in [0, 1, 63, 65, 256, u16::MAX] {
            assert!(resolve(0x410, size).is_err());
        }
        assert!(resolve(0xfff, 64).is_err());
    }

    #[test]
    fn every_listed_profile_has_one_bounded_main_flash_algorithm_that_fits_ram() {
        use crate::firmware_image::FLASH_START;
        use std::collections::HashSet;

        let registry = Registry::from_builtin_families();
        let mut ids = HashSet::new();
        let catalog = firmware_target_families();
        assert_eq!(catalog.len(), FAMILIES.len());
        for family in catalog {
            let id = family.device_id;
            assert!(ids.insert(id), "duplicate device ID {id:#x}");
            assert!(!family.capacities_kib.is_empty());
            assert!(family
                .capacities_kib
                .windows(2)
                .all(|pair| pair[0] < pair[1]));
            assert!(resolve(id, 0).is_err());
            assert!(resolve(id, u16::MAX).is_err());
            for size in family.capacities_kib {
                let detected = resolve(id, size).unwrap();
                assert_eq!(detected.name, family.name);
                let target = registry.get_target_by_name(detected.target).unwrap();
                let end = FLASH_START + detected.flash_size as u64;
                assert!(
                    target.memory_map.iter().any(|region| matches!(region,
                        MemoryRegion::Nvm(region) if region.range == (FLASH_START..end)
                    )),
                    "{} main Flash",
                    detected.target
                );
                let algorithms: Vec<_> = target
                    .flash_algorithms
                    .iter()
                    .filter(|algo| {
                        let range = &algo.flash_properties.address_range;
                        range.start == FLASH_START && range.end >= end
                    })
                    .collect();
                assert_eq!(algorithms.len(), 1, "{}", detected.target);
                let algorithm = FlashAlgorithm::assemble_from_raw_with_core(
                    algorithms[0],
                    &target.cores[0].name,
                    &target,
                )
                .unwrap_or_else(|error| panic!("{}: {error}", detected.target));
                let sector = algorithm.sector_info(end - 1).unwrap();
                let page_erase_size = match id {
                    0x444 | 0x445 | 0x440 | 0x420 | 0x412 | 0x410 => Some(1024),
                    0x448 | 0x442 | 0x428 | 0x414 | 0x418 | 0x439 | 0x422 | 0x446 | 0x438
                    | 0x432 | 0x466 | 0x456 | 0x460 | 0x468 | 0x479 | 0x464 | 0x435 | 0x462 => {
                        Some(2048)
                    }
                    _ => None,
                };
                if let Some(expected) = page_erase_size {
                    assert_eq!(sector.size, expected, "{}", detected.target);
                }
                let page = algorithm.page_info(end - 1).unwrap();
                assert_eq!(
                    sector.base_address + sector.size,
                    end,
                    "{}",
                    detected.target
                );
                assert_eq!(
                    page.base_address + u64::from(page.size),
                    end,
                    "{}",
                    detected.target
                );
                let mut loader = target.flash_loader();
                loader.add_data(FLASH_START, &[0; 4]).unwrap();
                loader.add_data(end - 4, &[0; 4]).unwrap();
            }
        }
    }

    #[test]
    fn read_cpuid_before_the_matching_debug_register_for_every_family() {
        for family in FAMILIES {
            let cpuid = 0x4100_0000 | family.signature.core_part << 4;
            let idcode = 0x2000_0000 | family.device_id;
            let dbg_address = match family.signature.core_part {
                0xc20 | 0xc60 => 0x4001_5800,
                _ => 0xe004_2000,
            };
            let mut registers = [(0xe000_ed00, cpuid), (dbg_address, idcode)].into_iter();
            let info = read_identity(|address| {
                let (expected, value) = registers.next().unwrap();
                assert_eq!(address, expected);
                Ok::<_, std::io::Error>(value)
            })
            .unwrap();
            assert_eq!(info, (idcode, family.signature.size_register));
        }
        assert!(read_identity(|address| {
            assert_eq!(address, 0xe000_ed00);
            Ok::<_, std::io::Error>(0xffff_ffff)
        })
        .is_err());
        assert!(size_register(0x444, 0x410c_c601).is_err());
        assert_eq!(size_register(0x444, 0x410c_c200).unwrap(), 0x1fff_f7cc);
        assert_eq!(size_register(0x466, 0x410c_c601).unwrap(), 0x1fff_75e0);
    }

    #[test]
    fn device_id_core_and_capacity_must_agree() {
        assert_eq!(
            size_register(0x1000_0411, 0x412f_c231).unwrap(),
            0x1fff_7a22
        );
        assert!(size_register(0x1000_0411, 0x410f_c241).is_err());
        assert!(size_register(0x413, 0x412f_c231).is_err());
        assert_eq!(size_register(0x413, 0x410f_c241).unwrap(), 0x1fff_7a22);
        assert_eq!(size_register(0x449, 0x410f_c271).unwrap(), 0x1ff0_f442);
        assert_eq!(size_register(0x452, 0x410f_c271).unwrap(), 0x1ff0_7a22);
        assert!(size_register(0x410, 0xffff_ffff).is_err());
        assert!(resolve(0x413, 256).is_err());
        assert!(resolve(0x410, 512).is_err());
        assert!(resolve(0x419, 1024).is_err());
        assert_eq!(resolve(0x413, 1024).unwrap().target, "STM32F407VGTx");
        assert_eq!(resolve(0x431, 512).unwrap().target, "STM32F411CEUx");
        assert_eq!(resolve(0x468, 128).unwrap().target, "STM32G431CBUx");
    }
}
