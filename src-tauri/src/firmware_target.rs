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

pub fn size_register(device_id: u32) -> Result<u64, String> {
    match device_id & 0xfff {
        0x410 => Ok(0x1fff_f7e0),
        0x431 => Ok(0x1fff_7a22),
        0x468 => Ok(0x1fff_75e0),
        id => Err(format!(
            "已读到器件 ID {id:#05X}，尚无该系列的自动 Flash 配置；当前支持 STM32F1 中容量、STM32F411 和 STM32G431"
        )),
    }
}

pub fn resolve(device_id: u32, size_kib: u16) -> Result<ResolvedTarget, String> {
    let device_id = device_id & 0xfff;
    let size_register = size_register(device_id)?;
    let (name, target, uid_register) = match (device_id, size_kib) {
        (0x410, 64) => ("STM32F1", "STM32F103C8Tx", 0x1fff_f7e8),
        (0x410, 128) => ("STM32F1", "STM32F103CBTx", 0x1fff_f7e8),
        (0x431, 256) => ("STM32F411", "STM32F411CCUx", 0x1fff_7a10),
        (0x431, 512) => ("STM32F411", "STM32F411CEUx", 0x1fff_7a10),
        (0x468, 32) => ("STM32G431", "STM32G431C6Ux", 0x1fff_7590),
        (0x468, 64) => ("STM32G431", "STM32G431C8Ux", 0x1fff_7590),
        (0x468, 128) => ("STM32G431", "STM32G431CBUx", 0x1fff_7590),
        _ => return Err(format!(
            "器件 ID {device_id:#05X} 的容量寄存器报告 {size_kib} KiB，未找到匹配的 Flash 算法；请检查供电、读保护及芯片资料"
        )),
    };
    Ok(ResolvedTarget {
        name,
        target,
        device_id,
        flash_size: usize::from(size_kib) * 1024,
        size_register,
        uid_register,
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
    fn all_detected_capacities_have_matching_builtin_main_flash_and_algorithms() {
        let registry = Registry::from_builtin_families();
        for (id, sizes) in [
            (0x410, vec![64, 128]),
            (0x431, vec![256, 512]),
            (0x468, vec![32, 64, 128]),
        ] {
            for size in sizes {
                let detected = resolve(id, size).unwrap();
                let target = registry.get_target_by_name(detected.target).unwrap();
                let main = target
                    .memory_map
                    .iter()
                    .find_map(|region| match region {
                        MemoryRegion::Nvm(region) if region.range.start == 0x0800_0000 => {
                            Some(region)
                        }
                        _ => None,
                    })
                    .unwrap();
                assert_eq!(
                    main.range.end - main.range.start,
                    detected.flash_size as u64
                );
                assert!(!target.flash_algorithms.is_empty());
            }
        }
    }
}
