# 系统架构

本文描述多产品上位机的长期边界。产品首页分别进入 WL1 轮腿小车、GameBox 游戏机、G431 FOC 电机、SmartKnob 旋钮、ESP32-C3 DeskPet / OTA、StickS3 无线调试与 PN532 NFC 工作台，各自拥有协议、会话与页面。WL1 的 feature/framework 固件通过兼容适配器接入，GameBox 独立接收现有只读按键协议；后续串口、CAN 或 UDP 接入应复用对应产品的领域模型，不能把 WL1 的运动命令套用到其他产品。

## 首版落地状态与 Rust / TypeScript 边界

当前工作台已完成前后端职责收口与契约统一：

- **单一类型契约真源（`tauri-specta`）**：所有 Tauri commands 与 5 类事件（`device:telemetry`、`device:log`、`device:connection`、`gamebox:event`、`desktop:lifecycle`）在 `src-tauri/src/bindings.rs` 集中注册，生成 `src/bindings.ts`，并由 `typescript_bindings_are_up_to_date` 单元测试守卫漂移。前端生产代码全部通过类型化 `commands.*` / `events.*` 访问后端，不再手写 `invoke(...)` 字符串；所有硬件协议命令均已强类型化，不再使用未类型化 JSON 载荷（仅 `pet_validate_project` 接收用户导入的不可信原始 JSON）。
- **核心协议与算法下沉至 Rust（`#![forbid(unsafe_code)]`）**：
  - `src-tauri/crates/smartknob-core`：独立 workspace crate，承载 SmartKnob 全量遥测解析与严格字段校验、float32 边界归一化、v1/v2 参考模式差异编码、1900 字节 UTF-8 帧长预算、未知设备扩展字段保留与自动校准/启动编排；`src-tauri/src/knob.rs` 持有会话级 `last_parsed` 快照并暴露 6 个强类型命令。
  - `src-tauri/crates/foc-drive`、`pc-monitor-core`、`pc-monitor-windows`、`serial-windows`：分别封装 G431 FOC 驱动协议、系统监控核心/Windows 采集与串口后端。
  - `src-tauri/src/` 领域模块：`protocol.rs` / `state.rs`（WL1 协议编解码、Flash 保存事务追踪与后端 Mock）、`kinematics.rs`（WL1 五连杆腿高正逆运动学）、`gamebox.rs`（只读串口与本地 `.bin` 固件容量/向量/CRC-32 检查）、`nfc_diff.rs` / `mifare.rs` / `nfc.rs`（PN532 通信与 MIFARE dump 字节级差异）、`deskpet_model.rs` / `deskpet.rs`（DeskPet 预设、校验、PET1 二进制编码与分块上传）、`c3_ota.rs` / `c3_ble_ota.rs`（ESP32-C3 Wi-Fi/BLE OTA）、`sticks3.rs` / `sticks3_network.rs`（StickS3 类型化 Wi-Fi/BLE 扫描与 W-DAP 引擎）。
- **React / TypeScript 展示层职责收窄**：保留页面布局、交互草稿与防抖、图表渲染及浅层 Liquid Glass 视觉效果；硬件协议解析、字节编解码、固件检验和状态机仲裁由 Rust 权威执行。

当前 `0.1.0` 的 WL1 工作台已实现 Tauri 命令边界、单会话设备服务、`Transport` trait、真实串口、Rust/浏览器 Mock、Legacy ASCII 编解码、事件遥测、写入安全锁和后端命令白名单。React 端保存最多 240 个绘图样本；Rust 接收端提供字节流分行、4096 字节失步锁定、连续解析失败阈值和双遥测通道健康超时。

GameBox 新增独立真实串口读取服务、八键诊断工作台、六游戏与六工具图鉴，以及本地 `.bin` 容量/向量/CRC-32 检查（由 Rust `gamebox_inspect_firmware` 执行）。原生和浏览器均可运行明确标记的无硬件演示；只有 Tauri 原生服务访问真实串口。该接口不发送任何探测或控制字节，串口与设备联调仍待实机验证，详见 [GameBox 接入指南](gamebox-integration.md)。

真实串口 writer 与“最后一次实际进入写入临界区的已校验腿高”由 Rust 会话和读取线程共享。故障线程先清除 `alive`，再按 writer → 腿高的统一锁顺序执行安全写入；普通发送在同一 writer 临界区内二次检查 `alive`，因此排队中的非零 `R` 或 `show*-y` 不能越过故障安全帧。故障随后交给独立线程按 `sessionId` 关闭后端会话，即使 WebView 卡死或事件丢失也不影响 Rust 安全收尾。

以下仍是明确的后续接口，而不是已经完成的能力：Replay/CAN/UDP 传输、固件身份握手与动态 capability、通用参数读回/逐项 ACK、记录文件、固件升级，以及可协商、可验证的固件侧运动看门狗。当前本地工作树仅对有效 `R` 帧实现了 250 ms 超时归零，HEAD 没有；`device_capabilities` 返回的是本机已知的 Legacy 静态描述，不能替代机器人握手。

Legacy 固件只接受文本命令，因此标定页和诊断页仍会把少量受限文本交给统一设备网关；Rust 会再次执行命令名、参数数量、有限值、范围、单行 ASCII 与 32 字节白名单校验。未来版本化协议应把这些入口收敛成结构化 DTO。

## 产品与会话隔离

产品首页负责工作台选择与遗留会话清理，设备通信由各自 Rust 模块持有。返回产品库前关闭当前产品会话，连接生命周期和事件携带 `sessionId`，避免旧连接的迟到数据污染新工作台。WL1 的写入白名单、遥测健康超时和运动收尾属于 WL1；GameBox 不复用这些写命令，也不把没有按键活动判定为遥测超时。

GameBox 的路径为：

```text
GameBox 页面
  → GameBoxGateway（src/bindings.ts 类型化 commands / events）
  → gamebox_connect / gamebox_disconnect / gamebox_snapshot / gamebox_inspect_firmware
  → 独立 Rust 串口 reader（115200 8N1，只读）
  → gamebox:event + sessionId
  → Rust / 展示层启动标识 / BTN 解析、八键状态和日志
```

串口字节在后端按行切分，后端/前端将已知 `FW2` 启动文本和 `BTN` 字段映射为类型化事件，未识别文本保留作诊断。启动文本只表示匹配已知协议标记，没有身份认证或 capability 协商；端口打开、看见启动标记和最近收到事件分别表示不同事实。设备没有屏幕、ADC、I²C 结果或设置回传，因此图鉴及硬件规格属于静态源码说明，不能显示成实时设备读数。

本地固件检查是独立纯数据流程：用户选择 `.bin` 后由 Rust 在主机检查当前应用区大小与 Cortex-M 初始向量，并计算 CRC-32；它不访问串口，也不提供升级权限。当前应用区从 `0x08000000` 开始，占 62 KiB，最后两个 1 KiB 页保留设置。未来固件包管理、分块传输与 bootloader 安装需要新增版本化能力和固件实现，当前不存在对应升级 API。

单片机烧录器、WL1、GameBox 与 StickS3 共用 `FirmwarePage → firmwareApi → Rust firmware/firmware_image → probe-rs`。WL1 固定 STM32F411CEU / 512 KiB。GameBox 固定 STM32F103C8T6 / 64 KiB，更新只写前 62 KiB，读取完整 64 KiB，不开放整片擦除。单片机烧录器通过 USB ST-Link / SWD 工作，StickS3 使用 USB DAP 或已验证的网络探针。两者共用 `auto`，由 `firmware_target.rs` 根据内核、器件 ID 和容量选择内置算法。界面的支持列表由同一张表生成，详见[单片机烧录器指南](programmer.md)。

产品库和独立窗口共用 `ProgrammerStudio`。独立构建通过 `tauri.programmer.conf.json`、`programmer.html` 和单独的 Cargo 输出目录生成。在 `lib.rs` 中按应用标识选择 `programmer.rs` 入口，只注册固件和 USB 支持命令，不加载产品会话、后台服务和托盘。两个进程通过用户缓存目录下的 `io.github.wl1.programmer/stlink.lock` 互斥访问 ST-Link，锁文件不保存设备或固件数据。控制中心内部还将固件任务与产品连接互斥。

离线文件解析和实测容量检查分开。自动模式按实测主 Flash 范围读写，烧录和擦除前再次核对 UID、器件 ID 与容量，烧录前复核文件 SHA-256。任务中阻止正常退出和返回产品库，USB 手动授权设置复用任务锁。读取和独立校验结束后恢复先前的核心运行状态，每次操作结束释放探针。该通道不依赖设备串口下行命令或 bootloader。

外置 SPI Flash 规划用于存储多个包、资源与恢复来源。STM32F103C8 不能直接从普通 SPI NOR 执行代码，每个安装到内部 Flash 的应用仍须符合内部容量；常驻 bootloader 还会减少可用应用区。新布局必须同步主机检查、链接地址、设置保留和断电恢复设计，不能把现在的 62 KiB 检查固定用于未来布局。源码依据和分阶段规划见 [GameBox 接入指南](gamebox-integration.md)。

## 架构目标

- 固件尚未完善时，前端仍可借助 Mock 与记录回放继续开发；
- 页面不接触串口字符串、端口句柄或底层帧；
- 所有可能改变机器人行为的操作在 Rust 边界再次校验；
- 明确区分机器人瞬时状态、当前连接会话和上位机持久偏好；
- 通过版本与能力描述新增功能，不通过散落的固件版本判断堆叠分支；
- 保持单仓库构建，不引入必须另行 clone 的运行时或协议子模块。

## 分层

```mermaid
flowchart LR
  UI[React 页面与组件] --> BIND[src/bindings.ts 生成契约]
  BIND --> CMD[Tauri commands / events]
  CMD --> APP[Rust 设备服务与会话状态]
  APP --> CORE[协议与核心 crate: smartknob-core / foc-drive / pc-monitor-core]
  CORE --> TRANSPORT[Transport 抽象]
  TRANSPORT --> MOCK[Mock / Replay]
  TRANSPORT --> SERIAL[Serial 115200 8N1]
  TRANSPORT -. 后续 .-> CAN[CAN]
  TRANSPORT -. 后续 .-> UDP[UDP]
```

### React 展示层

展示层负责页面布局、交互状态、图表和用户可理解的错误信息。所有前后端调用通过 `src/bindings.ts` 的类型化 `commands` / `events` 进入 Rust 边界；当前仅诊断与 Legacy 标定保留受限文本入口，且不能绕过设备网关和 Rust 白名单。

目录分工：

```text
src/
├── bindings.ts           # tauri-specta 自动生成的强类型命令与事件契约（由漂移测试守卫）
├── components/           # 各产品工作台 UI 与通用组件（含 LiquidGlass 视觉层）
├── data/                 # 静态产品/参数目录与图鉴元数据
├── lib/                  # 薄网关封装、纯展示工具与 UI 草稿编排
└── styles/               # 设计令牌、玻璃效果和降级样式

src-tauri/
├── crates/
│   ├── smartknob-core/   # SmartKnob 协议解析、校验、配置 diff 与启动工作流
│   ├── foc-drive/        # G431 FOC 驱动与 PDO 通信
│   ├── pc-monitor-core/  # 系统资源监控跨平台核心
│   ├── pc-monitor-windows/
│   └── serial-windows/
└── src/
    ├── bindings.rs       # tauri-specta 注册表与 TS 绑定导出/漂移测试
    ├── protocol.rs       # WL1 命令编码、遥测解析与 Flash 保存解析
    ├── state.rs          # WL1 会话状态、Mock 与 Flash 保存事务追踪
    ├── kinematics.rs     # WL1 五连杆腿高运动学
    ├── knob.rs           # SmartKnob 串口会话与 6 个强类型命令
    ├── deskpet_model.rs  # DeskPet 预设、校验与 PET1 二进制编码
    ├── deskpet.rs        # DeskPet 分块上传与设备命令
    ├── c3_ota.rs         # ESP32-C3 Wi-Fi OTA 检查与上传
    ├── c3_ble_ota.rs     # ESP32-C3 BLE OTA 分片传输
    ├── sticks3.rs        # StickS3 串口协议与 Wi-Fi/BLE 类型化工作流
    ├── sticks3_network.rs# StickS3 W-DAP 网络探测与引擎
    ├── gamebox.rs        # GameBox 只读串口与本地 .bin 检查
    └── nfc_diff.rs       # PN532 MIFARE dump 对比分析
```

### Tauri 命令边界

版本化接口的每条前端调用都经由 `tauri-specta` 生成的强类型 DTO 进出。当前 WL1 Legacy 兼容层额外保留一个受限的 `send_text_command`，其 Tauri command 负责：

1. 检查当前连接会话与设备身份；
2. 检查对应能力是否存在；
3. 对参数做有限值、范围、单位和危险级别校验；
4. 交给协议适配器编码，并再次检查 32 字节上限；
5. 通过传输层发送，关联应答、超时或取消；
6. 返回结构化结果，而不是把任意串口文本直接暴露给页面。

前端校验用于良好体验，Rust 校验才是不能绕过的信任边界。

### 设备服务与会话状态

每个产品的设备服务持有自己的活动连接、协议适配器和事件通道；具有写能力的产品另行管理发送队列和权限。端口句柄不得跨越 Tauri 边界，也不得由多个页面分别打开。

推荐状态机：

```text
Disconnected
  → Opening
  → Identifying
  → ReadyReadOnly / Ready
  → Closing
  → Disconnected

任意活动状态 → Faulted → Closing
```

只有 `Ready` 可以执行写参数；`Identifying`、版本不兼容或能力未知时均保持只读。

### 协议适配层

协议层把领域操作转换为具体固件命令，并把文本/二进制输入转换为结构化数据。现有 feature/framework 文本协议应单独作为“Legacy WL1”适配器，不应污染未来的版本化协议。

协议适配器至少负责：

- 命令名和参数格式；
- 字节级长度计算、结束符与编码；
- 响应关联、超时和固件错误解析；
- `showimu`、`showrpm` 输出的流式切分；
- PID 与 `legheight` 的范围/单位，以及 `R` 四字段运动目标映射；
- 能力映射和只读降级。

### Transport 抽象

Transport 只表达“打开、关闭、写入字节、接收字节、取消”，不理解 PID 或 IMU。

| 实现 | 用途 | 当前策略 |
|---|---|---|
| Mock 会话 | 无硬件界面开发、稳定演示 | 已实现；Tauri 走 Rust 事件链，纯浏览器提供本地预览 |
| ReplayTransport | 回放脱敏的串口记录、复现解析问题 | 未实现；在遥测格式稳定后加入 |
| SerialTransport | WL1 USB / 遥控器桥接 | USB 可选 9600 / 115200；遥控器固定 115200 |
| BluetoothTransport | ZX-D30 BLE UART / WL1 SoftEngine | 原生 btleplug，FFE2 写 / FFE1 通知，20 字节分包、单片 2 秒写入超时、350 ms 队列时效；复用 WL1 会话与命令校验 |
| GameBox 串口 reader | 当前 GameBox FW2 按键诊断 | 已实现独立只读服务；115200 8N1，无写接口，待实机联调 |
| CanTransport | 将来直接访问 CAN/CAN-FD | 仅保留接口，不猜测帧格式 |
| UdpTransport | 将来的网关或无线链路 | 仅保留接口，需另行定义身份与可靠性 |

Mock 不应通过 `if mock` 分支散布到页面。Tauri Mock 与 Serial 经过相同的 Rust 协议、会话状态和事件路径；纯浏览器预览没有 Rust 运行时，只提供经过同一白名单与范围测试约束的轻量模拟，不用于证明串口时序或机械安全。

## 版本化接口与能力协商

固件版本字符串只能用于诊断，不应成为唯一的功能开关。连接结果建议统一为：

```text
DeviceDescriptor
├── identity               # 产品、硬件和固件标识；未知字段允许为空
├── protocolVersion        # major.minor
├── capabilities[]         # 稳定的能力标识
├── limits                 # 已确认的安全范围与命令长度
├── settingsPersistence    # ram / nonvolatile / unknown
└── transport              # serial / mock / can / udp
```

能力标识采用稳定、可组合的名称，例如：

- `telemetry.imu`
- `telemetry.rpm`
- `tuning.pid`
- `geometry.leg-height`
- `motion.composite-target`
- `settings.readback`
- `settings.nonvolatile`

版本规则：

- `major` 不同表示语义或帧格式不兼容，默认只读；
- `minor` 增加只能新增兼容字段或能力；
- 未知字段必须忽略，未知能力不得被自动启用；
- UI 根据能力决定显示、禁用或解释性提示，不根据固件版本散落硬编码；
- 写操作除能力外还必须具有已确认的参数范围和单位。

### 旧固件回退

当前 feature/framework 固件尚未提供稳定的能力查询。兼容流程应保守：

1. 打开串口后不立即写入调参命令；
2. 仅在确认固件存在安全、无副作用的身份查询后才探测；
3. 无法识别时选择显式的“Legacy WL1”配置，而不是猜测；
4. 该配置只暴露已通过源码和实机共同确认的命令；
5. 不向旧固件自动发送未来设计的 `getcaps` 等未知命令，因为未知解析行为尚不确定；
6. 用户切换兼容配置或启用危险能力时保留审计记录。

## 状态的所有权

| 状态 | 示例 | 保存位置 | 生命周期 |
|---|---|---|---|
| 设备运行状态 | IMU、RPM、当前 PID | 机器人 SRAM / 会话镜像 | 未保存参数在重启后丢失，遥测只属于当前会话 |
| 设备已保存参数 | `save` 时的全部运动参数快照 | 机器人内部 Flash | 支持保存的固件在启动时恢复；独立于电脑档案 |
| 会话状态 | 当前端口、协议适配器、流订阅 | Rust 内存 | 断开即清理 |
| 上位机偏好 | 主题、面板布局、收藏参数方案 | 应用配置目录 | 可跨会话保留 |

界面分别提供“下发”“保存到 Flash”和上位机“档案”。WL1 下发先修改 SRAM；各参数组和自适应腿高入口的“保存到 Flash”都发送同一个 `save`，保存车上全部运动参数，不自动下发编辑草稿。设备保存与本地档案互不替代；GameBox 虽在设备内保存自身设置，上位机没有对应读写接口，本地固件检查也不代表文件已经存入设备。

保存通过统一设备网关和写入安全锁，串口直连、蓝牙直连及 Mock 可用，遥控器桥接禁止。Rust 端在 `state.rs` / `protocol.rs` 中追踪当前 `sessionId` 的 Flash 保存事务与 RX 应答，仅把 `save: ok` / `save: unchanged` 作为成功，处理固件拒绝、断连和 10 秒超时；发送完成本身不等于 Flash 保存完成。保存操作不自动执行 `control off/on` 或 `save recycle`。协议基线、快照字段与验证边界见[参数保存指南](parameter-flash-save.md)。

## 遥测数据流

`showimu -y` 会产生约 100 Hz 的姿态 CSV（HEAD 三字段；当前工作树追加 `a/ok`），`showrpm -y` 会产生约 20 Hz 的 A/B 轮速文本；对应 `-n` 命令停流。为避免阻塞 UI：

- 串口读取在后台任务执行；
- 解码器维护有界缓冲并处理半包、多包和异常字节；
- 解码器处理每一行，但向 WebView 的结构化遥测事件限制在 20 Hz，与图表刷新率一致；
- 每个连接生成不可复用的 `sessionId`；遥测、日志、掉线和写请求都携带它，迟到的旧会话事件不得污染或关闭新连接；
- WebView 启动或全量刷新时先安装事件监听，再无条件要求 Rust 关闭遗留会话并尝试发送中立帧；安全初始化完成前不开放连接操作；
- 高频数据进入固定容量环形缓冲，页面绘制采用限频后的快照；
- 慢消费者不得反压串口读取任务；超限数据应丢弃旧样本并增加计数；
- 高频 IMU/RPM 行不逐条复制到 React 终端；未来原始记录器应使用独立后端通道；
- IMU 与 RPM 各自携带最后更新时间；UI 分通道在 600 ms 后隐藏陈旧值，不能让仍活跃的 IMU 把旧 RPM（或反向）伪装成新样本，也不把端口存活等同于遥测健康；
- 断开连接后所有订阅和后台任务必须可取消并完成回收。

在 115200 baud 下不能假定所有遥测都能无限频率同时输出。实际采样率、行长度和带宽预算必须在台架上测量。

## 错误模型

错误至少分为以下类别，便于页面给出可执行建议：

- `Transport`：端口不存在、权限不足、拔出、读写失败；
- `Timeout`：命令未确认或遥测中断；
- `Protocol`：行过长、字段缺失、编码或校验失败；
- `Unsupported`：设备没有对应能力；
- `Validation`：参数越界、非有限数、命令超过 32 字节；
- `SafetyInterlock`：未满足写操作安全条件；
- `DeviceRejected`：固件明确拒绝命令；
- `Internal`：无法归类的软件错误。

面向用户的消息使用中文并给出下一步；诊断详情保留稳定错误码和脱敏上下文。不要在日志中记录个人路径、凭据或无限量原始数据。

## 安全与权限边界

- Tauri capabilities 只授予应用实际需要的命令与插件权限；
- 不开启通用 shell 执行，不允许前端传递任意命令名；
- 危险操作使用显式 allowlist 和结构化参数；
- 所有数值拒绝 `NaN`、无穷大和单位不明确的输入；
- 通信断开时停止发送并将 UI 置为未知状态，不能保留“已安全停止”的假象；
- 运动安全最终必须由固件看门狗、限位、限流和物理急停保证。

详细操作要求见[安全指南](safety.md)。

## 测试边界

- 契约守卫：`src-tauri/src/bindings.rs` 的 `typescript_bindings_are_up_to_date` 确保 Rust DTO 与 `src/bindings.ts` 零漂移；
- 前端：纯展示逻辑、参数表单、能力驱动显示和 UI 草稿状态转换；
- 协议与算法（Rust 单元测试）：命令长度边界、数值格式、半包/粘包、乱码、异常行、SmartKnob 8 份黄金样本（v5/v8/v20/v21/v22/reference-modes）、PET1 二进制编码、五连杆运动学、MIFARE dump 差异与本地 `.bin` 固件校验；
- Transport：Mock 的延迟、超时、拔出、回环 TCP/串口测试和乱序场景；
- Tauri command：无能力、只读状态、范围错误和取消；
- 硬件台架：真实串口格式、参数单位、上下限、掉线与急停恢复；
- GameBox：真实启动文本和八键事件、只读串口、拔线重连、旧会话隔离；本地固件容量与向量异常、CRC-32；外置 Flash 与升级恢复仍属后续独立验证范围。

实机测试不能被 Mock 测试替代，Mock 也不应声称证明了机械安全。
