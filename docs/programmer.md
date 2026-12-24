# 单片机烧录器

打开 **单片机烧录器** 就可以选文件和连接目标板，无需选择产品或建立串口连接。首版支持 **STM32 + USB ST-Link + SWD**，通过内置 probe-rs 工作。浏览器只能预览界面。

> **先导出备份。** 通用模式允许访问实测容量内的整个主 Flash，可能覆盖 bootloader 和参数区。需要保留 GameBox 末尾 2 KiB 设置时，请用游戏机的“固件与 Flash”页面。操作前断开电机等负载，保证目标板供电稳定。

## 启动

- 从仓库根目录运行 `npm run dev:programmer` 启动**独立应用**。运行 `npm run build:programmer` 生成可执行文件，Windows 默认路径为 `src-tauri/target/programmer/release/mcu-programmer.exe`，直接双击即可。运行环境与控制中心一样需要系统 WebView，无需安装其他烧录命令行工具。
- 在**控制中心**的产品库里也能打开“单片机烧录器”。两处使用相同的界面、文件解析和烧录引擎。独立应用有自己的窗口和单实例标识，启动时不会打开控制中心、托盘或产品会话。

两个入口在同一用户下共用 ST-Link 任务锁，操作完成后释放。请先断开其他控制会话，并关闭占用探针的 IDE、OpenOCD 等程序。

## 烧录一次固件

1. 目标板单独供电。按目标板和探针文档接好 GND、SWDIO、SWCLK 和目标参考电压 VTref，核对电平。使用“复位下连接”时还需连接 NRST。
2. 插入 USB，点击 **刷新烧录器**。只有一个可用探针时会自动选择。多个探针请核对序列号，标识完全相同时只保留一个。若缺少驱动或权限，可在“USB 驱动与权限设置”中手动授权。Windows x64 和 Linux 的设置流程见 [USB 支持说明](wl1-firmware.md)。启动时不会自动修改驱动。
3. 点击 **连接并识别**，核对器件系列、ID、UID、实测容量和地址范围。默认 1000 kHz，连接不稳定可降低至 400 或 100 kHz。每次任务结束会释放探针，换板后请重新识别。
4. 首次改写前点击 **读取全部 Flash**，在数据区核对结果并 **导出 BIN 备份**。读取和独立校验会暂时停止内核，结束时尝试恢复原有运行状态。离开页面前保存需要保留的快照。写入、擦除、切换探针后，旧快照会标为过期。
5. 选择不超过 16 MiB 的非空文件。BIN 默认地址为 `0x08000000`，带引导程序的板卡应按固件链接地址填写。Intel HEX 使用记录地址，ELF / AXF 使用已链接的 32 位小端 ARM ELF 中各加载段的物理地址。可在连接前检查文件，连接后还会按实测主 Flash 逐段检查。
6. 点击 **烧录固件**。核对探针、UID、文件 SHA-256 和每个写入区间后确认。只擦除涉及的扇区，保留文件范围外的内容。写完回读校验，成功后自动复位运行。操作中请勿拔线、强行退出或断电。
7. 如只需比较文件和设备，使用 **仅校验文件与 Flash**。它只比较文件覆盖的地址。**复位运行** 可以单独启动目标。

**擦除全部 Flash** 是单独的高风险操作，正常烧录无需预先整片擦除。输入 `ERASE` 并确认后，程序会清空主 Flash，再逐字节检查是否全部为 `FF`。此操作会删除所有用户程序和参数。工具不改写系统引导 ROM、OTP 或选项字节，不自动解除读保护。

## 支持的目标

以下是内置的 35 个器件 ID 和 83 种 ID 与容量组合。它们经过离线算法与地址边界检查，尚未逐一实机验证。同一个 ID 可能对应不同封装或料号，表内的容量是该组支持的组合，不能据此推断具体型号。应用内的“支持的 STM32 系列与容量”直接读取[后端配置表](../src-tauri/src/firmware_target.rs)。

| 器件 ID | 系列 | 主 Flash 容量（KiB） |
| --- | --- | --- |
| `0x444` | STM32F031/038 | 16、32 |
| `0x445` | STM32F042/048 | 16、32 |
| `0x440` | STM32F051/058 | 16、32、64 |
| `0x448` | STM32F071/072/078 | 64、128 |
| `0x442` | STM32F091/098 | 128、256 |
| `0x420` | STM32F100 | 16、32、64、128 |
| `0x428` | STM32F100 | 256、384、512 |
| `0x412` | STM32F101/102/103 | 16、32 |
| `0x410` | STM32F101/102/103 | 64、128 |
| `0x414` | STM32F101/103 | 256、384、512 |
| `0x418` | STM32F105/107 | 64、128、256 |
| `0x411` | STM32F205/207/215/217 | 128、256、512、768、1024 |
| `0x439` | STM32F302/318 | 32、64 |
| `0x422` | STM32F302/303/358 | 128、256 |
| `0x446` | STM32F302/303/398 | 384、512 |
| `0x438` | STM32F303/328/334 | 16、32、64 |
| `0x432` | STM32F373/378 | 64、128、256 |
| `0x423` | STM32F401 | 128、256 |
| `0x433` | STM32F401 | 384、512 |
| `0x413` | STM32F405/407/415/417 | 512、1024 |
| `0x458` | STM32F410 | 64、128 |
| `0x431` | STM32F411 | 256、512 |
| `0x441` | STM32F412 | 512、1024 |
| `0x463` | STM32F413/423 | 1024、1536 |
| `0x421` | STM32F446 | 256、512 |
| `0x452` | STM32F72x/73x | 256、512 |
| `0x449` | STM32F74x/75x | 512、1024 |
| `0x466` | STM32G030/031/041 | 16、32、64 |
| `0x456` | STM32G050/051/061 | 32、64 |
| `0x460` | STM32G070/071/081 | 64、128 |
| `0x468` | STM32G431/441 | 32、64、128 |
| `0x479` | STM32G491/4A1 | 256、512 |
| `0x464` | STM32L41x/42x | 64、128 |
| `0x435` | STM32L43x/44x | 128、256 |
| `0x462` | STM32L45x/46x | 256、512 |

自动识别同时校验内核标识、器件 ID、容量和 UID。未知 ID、无匹配容量、内核不符或无效 UID 均会停止操作。烧录和擦除前还会重新读取并对照确认时的器件 ID、容量和 UID。文件范围检查无法判断固件是否适合这块板，仍需核对板型和链接布局。

## 维护和验证

- 自动模式与 StickS3 共用识别表。固定的 WL1 与 GameBox 继续使用各自的容量和分区限制。新增配置需选择兼容的内置算法，检查实际 SRAM、擦除页和主 Flash 末端。芯片布局依赖选项字节时，先实现并验证对应的布局识别。
- 器件 ID 与调试地址可对照 OpenOCD 的 [F0、F1、F3](https://github.com/openocd-org/openocd/blob/master/src/flash/nor/stm32f1x.c#L690-L911)、[F2、F4、F7](https://github.com/openocd-org/openocd/blob/master/src/flash/nor/stm32f2x.c#L888-L1033) 和 [G0、G4、L4](https://github.com/openocd-org/openocd/blob/master/src/flash/nor/stm32l4x.h#L73-L103) 定义。内核检查可拒绝上报 F2 器件 ID 的早期 F4。
- 容量和 UID 的寄存器地址取自 ST CMSIS 设备头文件，包括 [F0](https://github.com/STMicroelectronics/cmsis-device-f0/blob/master/Include/stm32f031x6.h)、[F1](https://github.com/STMicroelectronics/cmsis-device-f1/blob/master/Include/stm32f103xe.h)、[F2](https://github.com/STMicroelectronics/cmsis-device-f2/blob/master/Include/stm32f205xx.h)、[F3](https://github.com/STMicroelectronics/cmsis-device-f3/blob/master/Include/stm32f303xc.h)、[F4](https://github.com/STMicroelectronics/cmsis-device-f4/blob/master/Include/stm32f407xx.h)、[F72x](https://github.com/STMicroelectronics/cmsis-device-f7/blob/master/Include/stm32f722xx.h)、[F74x](https://github.com/STMicroelectronics/cmsis-device-f7/blob/master/Include/stm32f746xx.h)、[G0](https://github.com/STMicroelectronics/cmsis-device-g0/blob/master/Include/stm32g031xx.h)、[G4](https://github.com/STMicroelectronics/cmsis-device-g4/blob/master/Include/stm32g431xx.h)、[L4](https://github.com/STMicroelectronics/cmsis-device-l4/blob/master/Include/stm32l431xx.h)。两组 F7 的地址不同。
- `npm run check` 运行前端检查及 Rust 工作区离线逻辑测试。`npm run build:programmer-ui` 单独检查独立前端构建。普通测试无需外接设备。
- 可选的只读实机测试需要一块已知目标板、明确的 ST-Link 标识和来自独立工具的完整 BIN 备份。设置 `WL1_SWD_PROBE` 为 `0483:PID:序列号`（PID 使用四位小写十六进制），`WL1_SWD_BASELINE` 为备份路径。可选 `WL1_SWD_SPEED` 指定频率，默认 100 kHz。以下测试只识别、读回、比对和检查越界拒绝，可能暂停目标程序。确需保存输出时才将 `WL1_SWD_OUTPUT` 设为独立的空目录。

```powershell
cargo test --manifest-path src-tauri/Cargo.toml --lib programmer_stlink_automatic_capacity_read_and_verify -- --ignored
```

对新型号进行实机写入验证时，使用可恢复的测试板和独立备份，分别核对小范围更新、未覆盖字节、独立工具回读、断线提示与原程序恢复。
