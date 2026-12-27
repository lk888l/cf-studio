import {
  Activity,
  AlertTriangle,
  ArrowLeft,
  ArrowRight,
  Bluetooth,
  Boxes,
  Cable,
  Clock,
  Command,
  Copy,
  Cpu,
  CreditCard,
  FileCode2,
  Gamepad2,
  Gauge,
  KeyRound,
  Keyboard,
  Moon,
  Music2,
  PawPrint,
  RefreshCw,
  Search,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
  Sun,
  Upload,
  Wifi,
  X,
} from "lucide-react";
import { useMemo, useState, type ReactNode } from "react";

import { usePcMonitor } from "../lib/pc-monitor";
import type { PersonalizationSettings, ProductId } from "../types";
import { BackgroundButton } from "./BackgroundButton";
import { LiquidGlass } from "./LiquidGlass";
import { PersonalizationPage } from "./pages/PersonalizationPage";

export type { ProductId };

type ProductCategory = "all" | "workbench" | "tool" | "preview";

interface ProductCardItem {
  id: ProductId;
  category: Exclude<ProductCategory, "all">;
  className?: string;
  model: string;
  availability: string;
  title: string;
  description: string;
  features: Array<{ icon: ReactNode; label: string }>;
  actionLabel: string;
  launchingLabel?: string;
  keywords: string;
  visual: ReactNode;
}

interface ProductHomeProps {
  safetyState: "checking" | "ready" | "error";
  pianoPreviewEnabled: boolean;
  safetyError: string | null;
  launching: ProductId | null;
  resolvedTheme: "light" | "dark";
  personalization: PersonalizationSettings;
  personalizationPersisted: boolean;
  onPersonalizationChange: (settings: PersonalizationSettings) => void;
  onRetrySafety: () => void;
  onOpenQuickSwitcher: () => void;
  onOpenProduct: (id: ProductId) => void;
}

const productItems: ProductCardItem[] = [
  {
    id: "motor",
    category: "workbench",
    className: "product-card--motor",
    model: "FOC / G431",
    availability: "USB-CAN FD",
    title: "G431 无刷电机",
    description: "通过 gs_usb 监视电机、周期驱动、配置对象字典与 PDO 映射。",
    features: [
      { icon: <Activity size={14} />, label: "实时反馈" },
      { icon: <SlidersHorizontal size={14} />, label: "参数与校准" },
      { icon: <Gauge size={14} />, label: "FOC 驱动" },
    ],
    actionLabel: "进入电机驱动台",
    keywords: "motor foc g431 stm32 can fd gs_usb 无刷电机 驱动台",
    visual: (
      <svg viewBox="0 0 520 300" aria-hidden="true" fill="none">
        <ellipse cx="260" cy="254" rx="126" ry="13" fill="#23585b" opacity=".13" />
        <circle cx="260" cy="148" r="94" fill="#204b50" />
        <circle cx="260" cy="148" r="77" stroke="#81aaa5" strokeWidth="14" />
        {Array.from({ length: 12 }, (_, index) => (
          <path
            key={index}
            d="M250 82q10-8 20 0l-4 22h-12Z"
            fill="#f0aa69"
            transform={`rotate(${index * 30} 260 148)`}
          />
        ))}
        <circle cx="260" cy="148" r="36" fill="#d1ded7" />
        <circle cx="260" cy="148" r="15" fill="#34595b" />
        <path d="M351 149h56m-4-9 12 9-12 9" stroke="#427b76" strokeWidth="3" />
      </svg>
    ),
  },
  {
    id: "knob",
    category: "workbench",
    className: "product-card--knob",
    model: "ESP32-S3 / STM32G431",
    availability: "FOC 力反馈 · USB",
    title: "智能旋钮",
    description: "通过 USB 调整档位、回中和模拟零摩擦手感，查看转速与电流。触觉控制在旋钮上独立运行。",
    features: [
      { icon: <SlidersHorizontal size={14} />, label: "多模式手感" },
      { icon: <Activity size={14} />, label: "电流跟踪" },
      { icon: <Cpu size={14} />, label: "MT6701 / DRV8316" },
    ],
    actionLabel: "进入旋钮工作台",
    keywords: "knob smartknob esp32-s3 stm32g431 g431 haptic foc 22008 g2208 mt6701 drv8316 frictionless 智能旋钮 力反馈 模拟零摩擦 无摩擦",
    visual: (
      <svg viewBox="0 0 520 300" aria-hidden="true">
        <ellipse cx="260" cy="259" rx="112" ry="15" fill="#264d4b" opacity=".12" />
        <circle cx="260" cy="150" r="112" fill="#d4e2df" stroke="#fff" strokeWidth="3" />
        <circle cx="260" cy="150" r="93" fill="#273e47" />
        <circle cx="260" cy="150" r="83" fill="none" stroke="#4c666e" />
        <path d="M260 74v18" stroke="#9ce8d4" strokeWidth="6" strokeLinecap="round" />
        <text x="260" y="169" textAnchor="middle" fill="#eef4f5" fontSize="46">12</text>
        <text x="260" y="193" textAnchor="middle" fill="#a8c0cd" fontSize="10" letterSpacing="3">SMART KNOB</text>
      </svg>
    ),
  },
  {
    id: "wl1",
    category: "workbench",
    className: "product-card--wl1",
    model: "WL1",
    availability: "串口 / BLE / 遥控器",
    title: "WL1 轮腿小车",
    description: "连接、遥测、运动学分析、PID 调校与实时控制集中在一个工作台。",
    features: [
      { icon: <Activity size={14} />, label: "实时遥测" },
      { icon: <SlidersHorizontal size={14} />, label: "参数调校" },
      { icon: <Gauge size={14} />, label: "运动控制" },
    ],
    actionLabel: "进入 WL1 工作台",
    keywords: "wl1 robot 轮腿小车 机器人 pid 遥测 蓝牙 串口",
    visual: (
      <svg viewBox="0 0 520 300" aria-hidden="true">
        <defs>
          <linearGradient id="hubRobotBody" x1="0" y1="0" x2="1" y2="1">
            <stop offset="0" stopColor="#ffffff" />
            <stop offset="0.55" stopColor="#dfe8ff" />
            <stop offset="1" stopColor="#aebfe8" />
          </linearGradient>
          <linearGradient id="hubRobotWheel" x1="0" y1="0" x2="1" y2="1">
            <stop offset="0" stopColor="#34445f" />
            <stop offset="1" stopColor="#101827" />
          </linearGradient>
          <filter id="hubRobotShadow" x="-40%" y="-40%" width="180%" height="190%">
            <feDropShadow dx="0" dy="17" stdDeviation="14" floodColor="#294369" floodOpacity=".22" />
          </filter>
        </defs>
        <ellipse cx="260" cy="264" rx="176" ry="20" fill="#7798c7" opacity=".15" />
        <g filter="url(#hubRobotShadow)">
          <circle cx="120" cy="229" r="52" fill="url(#hubRobotWheel)" />
          <circle cx="120" cy="229" r="35" fill="#35455f" stroke="#8294b4" strokeWidth="4" />
          <circle cx="120" cy="229" r="13" fill="#d2dff2" />
          <path d="M120 194v70M85 229h70M95 204l50 50M145 204l-50 50" stroke="#91a5c3" strokeWidth="3" opacity=".54" />
          <circle cx="400" cy="229" r="52" fill="url(#hubRobotWheel)" />
          <circle cx="400" cy="229" r="35" fill="#35455f" stroke="#8294b4" strokeWidth="4" />
          <circle cx="400" cy="229" r="13" fill="#d2dff2" />
          <path d="M400 194v70M365 229h70M375 204l50 50M425 204l-50 50" stroke="#91a5c3" strokeWidth="3" opacity=".54" />
          <path d="M191 123l-43 55-28 39M329 123l43 55 28 39" fill="none" stroke="#63789b" strokeWidth="14" strokeLinecap="round" strokeLinejoin="round" />
          <circle cx="148" cy="178" r="12" fill="#eef4ff" stroke="#7187aa" strokeWidth="5" />
          <circle cx="372" cy="178" r="12" fill="#eef4ff" stroke="#7187aa" strokeWidth="5" />
          <rect x="155" y="55" width="210" height="91" rx="34" fill="url(#hubRobotBody)" stroke="#fff" strokeWidth="4" />
          <path d="M180 69h160" stroke="#fff" strokeWidth="7" strokeLinecap="round" opacity=".7" />
          <rect x="205" y="84" width="110" height="30" rx="15" fill="#172238" />
          <circle cx="232" cy="99" r="6" fill="#6d82ff" />
          <circle cx="288" cy="99" r="6" fill="#6d82ff" />
          <path d="M247 126h26" stroke="#8294b0" strokeWidth="4" strokeLinecap="round" />
        </g>
      </svg>
    ),
  },
  {
    id: "pet",
    category: "workbench",
    className: "product-card--pet",
    model: "ESP32-C3 · OLED",
    availability: "OLED 桌宠 · Wi-Fi 监控",
    title: "ESP32-C3 桌宠与监控",
    description: "编辑像素动作、预览表情，或通过 Wi-Fi 把电脑 CPU、内存与 GPU 状态实时推送到 OLED。",
    features: [
      { icon: <PawPrint size={14} />, label: "4 种小伙伴" },
      { icon: <Wifi size={14} />, label: "无线监控" },
      { icon: <Cable size={14} />, label: "USB 上传" },
    ],
    actionLabel: "进入 ESP32-C3 工作台",
    keywords: "pet esp32-c3 oled 桌宠 像素 电脑监控 gpu cpu wifi ota",
    visual: (
      <svg viewBox="0 0 520 300" aria-hidden="true">
        <defs>
          <linearGradient id="hubPetBody" x1="0" y1="0" x2="1" y2="1">
            <stop offset="0" stopColor="#ede2f6" />
            <stop offset="1" stopColor="#c6afd9" />
          </linearGradient>
        </defs>
        <ellipse cx="260" cy="260" rx="145" ry="15" fill="#806194" opacity=".1" />
        <g transform="rotate(-5 260 150)">
          <rect x="115" y="51" width="290" height="199" rx="35" fill="url(#hubPetBody)" stroke="#fff" strokeWidth="3" />
          <rect x="140" y="85" width="240" height="128" rx="14" fill="#26343d" />
          <rect x="149" y="94" width="222" height="110" rx="7" fill="#15242b" />
          <g fill="#d0f5df">
            <rect x="192" y="122" width="37" height="55" rx="17" />
            <rect x="292" y="122" width="37" height="55" rx="17" />
          </g>
          <g fill="#15242b">
            <rect x="200" y="128" width="9" height="10" rx="2" />
            <rect x="300" y="128" width="9" height="10" rx="2" />
          </g>
          <circle cx="374" cy="70" r="3" fill="#8ebda5" />
          <text x="141" y="73" fill="#a78abb" fontSize="8" fontFamily="monospace" letterSpacing="2">POCKET COMPANION</text>
          <text x="145" y="233" fill="#a68db9" fontSize="8" fontFamily="monospace">ESP32-C3</text>
          <g fill="#b29ac4">
            <circle cx="348" cy="229" r="3" />
            <circle cx="359" cy="229" r="3" />
            <circle cx="370" cy="229" r="3" />
          </g>
        </g>
        <path d="M95 72h10m-5-5v10M424 197h12m-6-6v12" stroke="#bea5d0" strokeWidth="2" strokeLinecap="round" />
      </svg>
    ),
  },
  {
    id: "sticks3",
    category: "workbench",
    className: "product-card--sticks3",
    model: "M5 STICKS3",
    availability: "USB / Wi-Fi 调试烧录",
    title: "StickS3 多功能终端",
    description: "通过 USB 配网、按 IP 添加无线探针，在同一工作区切换 USB / Wi-Fi 与 SWD / JTAG 烧录。",
    features: [
      { icon: <Wifi size={14} />, label: "Wi-Fi 配网" },
      { icon: <Bluetooth size={14} />, label: "蓝牙连接" },
      { icon: <Cpu size={14} />, label: "SWD / JTAG" },
    ],
    actionLabel: "进入 StickS3 工作台",
    keywords: "sticks3 m5 esp32-s3 swd jtag cmsis-dap wifi ble 无线调试 烧录",
    visual: (
      <svg viewBox="0 0 520 300" aria-hidden="true">
        <defs>
          <linearGradient id="hubS3Body" x1="0" y1="0" x2="1" y2="1">
            <stop offset="0" stopColor="#ffb460" />
            <stop offset="1" stopColor="#e76b2e" />
          </linearGradient>
        </defs>
        <ellipse cx="260" cy="271" rx="117" ry="13" fill="#874d2f" opacity=".13" />
        <g transform="rotate(-12 260 151)">
          <rect x="183" y="26" width="154" height="245" rx="34" fill="url(#hubS3Body)" stroke="#ffe9d5" strokeWidth="4" />
          <rect x="197" y="41" width="126" height="188" rx="24" fill="#292d36" />
          <rect x="207" y="52" width="106" height="164" rx="15" fill="#152332" />
          <g fill="none" stroke="#ffb66b" strokeWidth="6" strokeLinecap="round">
            <path d="M232 105q28-25 56 0M243 118q17-14 34 0" />
            <path d="M260 136v1" />
          </g>
          <text x="260" y="166" textAnchor="middle" fill="#fce1bb" fontSize="18" fontFamily="sans-serif" fontWeight="600">StickS3</text>
          <text x="260" y="189" textAnchor="middle" fill="#91a5b9" fontSize="10" fontFamily="sans-serif">CONNECTED TO IDEAS</text>
          <rect x="240" y="240" width="40" height="9" rx="4.5" fill="#ae4c24" />
          <rect x="337" y="82" width="6" height="31" rx="3" fill="#cf6129" />
        </g>
      </svg>
    ),
  },
  {
    id: "gamebox",
    category: "workbench",
    className: "product-card--gamebox",
    model: "STM32 GAMEBOX",
    availability: "串口只读接入",
    title: "GameBox 游戏机",
    description: "查看按键与串口日志，浏览游戏图鉴，通过 ST-Link 更新固件和备份 Flash。",
    features: [
      { icon: <Gamepad2 size={14} />, label: "按键监视" },
      { icon: <Cable size={14} />, label: "串口日志" },
      { icon: <FileCode2 size={14} />, label: "烧录与备份" },
    ],
    actionLabel: "进入 GameBox 工作台",
    keywords: "gamebox stm32 游戏机 按键 串口 日志 烧录 备份",
    visual: (
      <svg viewBox="0 0 520 300" aria-hidden="true">
        <defs>
          <linearGradient id="hubGameBoxBody" x1="0" y1="0" x2="1" y2="1">
            <stop offset="0" stopColor="#fbfef6" />
            <stop offset="1" stopColor="#cadbca" />
          </linearGradient>
        </defs>
        <ellipse cx="260" cy="267" rx="160" ry="16" fill="#255c48" opacity=".12" />
        <rect x="91" y="38" width="338" height="222" rx="44" fill="url(#hubGameBoxBody)" stroke="#fff" strokeWidth="4" />
        <rect x="157" y="61" width="206" height="121" rx="17" fill="#294d40" />
        <rect x="171" y="73" width="178" height="97" rx="6" fill="#c2d5a0" />
        <g fill="#405b35">
          <path d="M191 149v-18h14v-14h14v14h14v-14h14v14h14v18h-14v-5h-42v5z" />
          <path d="M204 103h7v7h-7zm14 0h7v7h-7zm63 24h7v22h-7zm-7 7h21v7h-21zm40-44h7v7h-7zm11 11h7v7h-7z" />
          <path d="M185 156h150v3H185z" />
        </g>
        <path d="M132 199h15v-15h16v15h15v16h-15v15h-16v-15h-15z" fill="#3a5149" />
        <circle cx="344" cy="218" r="13" fill="#428c71" stroke="#fff" strokeWidth="2" />
        <circle cx="378" cy="196" r="13" fill="#da8f59" stroke="#fff" strokeWidth="2" />
        <rect x="219" y="224" width="28" height="8" rx="4" fill="#829b8b" />
        <rect x="263" y="224" width="28" height="8" rx="4" fill="#829b8b" />
      </svg>
    ),
  },
  {
    id: "nfc",
    category: "workbench",
    className: "product-card--nfc",
    model: "PN532",
    availability: "串口接入",
    title: "PN532 读卡器",
    description: "读取 MIFARE 门卡全部扇区，备份与对比数据，并支持复制写入新卡。",
    features: [
      { icon: <CreditCard size={14} />, label: "整卡读取" },
      { icon: <KeyRound size={14} />, label: "密钥字典" },
      { icon: <Copy size={14} />, label: "复制写入" },
    ],
    actionLabel: "进入 NFC 工作台",
    keywords: "nfc pn532 mifare 读卡器 门卡 扇区 复制 对比",
    visual: (
      <svg viewBox="0 0 520 300" aria-hidden="true">
        <defs>
          <linearGradient id="hubNfcCard" x1="0" y1="0" x2="1" y2="1">
            <stop offset="0" stopColor="#fdfdff" />
            <stop offset="0.55" stopColor="#dde5fb" />
            <stop offset="1" stopColor="#b3c2ee" />
          </linearGradient>
          <linearGradient id="hubNfcBoard" x1="0" y1="0" x2="1" y2="1">
            <stop offset="0" stopColor="#2f51c4" />
            <stop offset="1" stopColor="#1d3487" />
          </linearGradient>
          <filter id="hubNfcShadow" x="-40%" y="-40%" width="180%" height="190%">
            <feDropShadow dx="0" dy="16" stdDeviation="14" floodColor="#2b3f88" floodOpacity=".24" />
          </filter>
        </defs>
        <ellipse cx="260" cy="264" rx="172" ry="19" fill="#5f7ac2" opacity=".16" />
        <g filter="url(#hubNfcShadow)">
          <rect x="163" y="43" width="196" height="219" rx="24" fill="url(#hubNfcBoard)" stroke="#fff" strokeWidth="4" />
          <rect x="188" y="70" width="146" height="76" rx="11" fill="#eef2ff" opacity=".92" />
          <g fill="none" stroke="#2f51c4" strokeWidth="4" strokeLinecap="round">
            <path d="M243 108a22 22 0 0 1 0-24" />
            <path d="M252 118a36 36 0 0 1 0-44" />
            <path d="M233 98a9 9 0 0 1 0-8" />
          </g>
          <circle cx="267" cy="94" r="5" fill="#2f51c4" />
          <rect x="203" y="206" width="34" height="22" rx="5" fill="#16235c" />
          <g fill="#8ea2e8">
            <rect x="209" y="212" width="4" height="10" />
            <rect x="217" y="212" width="4" height="10" />
            <rect x="225" y="212" width="4" height="10" />
          </g>
          <g fill="#f4c96b">
            {Array.from({ length: 6 }, (_, index) => (
              <rect key={index} x={256 + (index % 2) * 15} y={206 + Math.floor(index / 2) * 9} width="10" height="6" rx="1.5" />
            ))}
          </g>
          <g fill="#a9b8ee">
            {Array.from({ length: 8 }, (_, index) => (
              <rect key={index} x="172" y={82 + index * 17} width="11" height="6" rx="2" />
            ))}
          </g>
          <g fill="#a9b8ee">
            {Array.from({ length: 4 }, (_, index) => (
              <rect key={index} x="188" y="243" width="11" height="6" rx="2" />
            ))}
          </g>
          <path d="M300 178h44v13h-44z" fill="#16235c" />
          <path d="M300 199h44v13h-44z" fill="#16235c" />
        </g>
        <g transform="translate(358 92) rotate(14)" filter="url(#hubNfcShadow)">
          <rect x="0" y="0" width="126" height="80" rx="12" fill="url(#hubNfcCard)" stroke="#fff" strokeWidth="3.5" />
          <rect x="14" y="17" width="30" height="23" rx="4" fill="#e3b75c" />
          <path d="M14 28h30M29 17v23" stroke="#b98f35" strokeWidth="1.6" />
          <rect x="58" y="52" width="52" height="6" rx="3" fill="#93a6dc" />
          <rect x="58" y="63" width="34" height="5" rx="2.5" fill="#b2c0e8" />
        </g>
      </svg>
    ),
  },
  {
    id: "programmer",
    category: "tool",
    className: "product-card--programmer",
    model: "ST-LINK / SWD",
    availability: "通用工具 · USB",
    title: "单片机烧录器",
    description: "通过 ST-Link 自动识别 STM32 和 Flash 容量，烧录本地固件、回读校验或导出备份。",
    features: [
      { icon: <Cpu size={14} />, label: "芯片识别" },
      { icon: <FileCode2 size={14} />, label: "固件烧录" },
      { icon: <ShieldCheck size={14} />, label: "校验与备份" },
    ],
    actionLabel: "打开单片机烧录器",
    launchingLabel: "正在打开烧录器…",
    keywords: "programmer st-link swd stm32 flash 单片机烧录器 固件 校验 备份",
    visual: (
      <svg viewBox="0 0 520 300" fill="none" aria-hidden="true">
        <defs>
          <linearGradient id="hubProgrammerBoard" x1="0" y1="0" x2="1" y2="1">
            <stop stopColor="#308a98" />
            <stop offset="1" stopColor="#125368" />
          </linearGradient>
        </defs>
        <ellipse cx="262" cy="266" rx="168" ry="14" fill="#24667a" opacity=".13" />
        <g transform="rotate(-7 260 150)">
          <rect x="96" y="61" width="328" height="197" rx="24" fill="#164254" />
          <rect x="96" y="54" width="328" height="197" rx="24" fill="url(#hubProgrammerBoard)" stroke="#bfe9e9" strokeWidth="3" />
          <path d="M115 114h58l23 23h55m-135 55h61l27-27h82m8-32h32l23-23h54m-113 57h40l23 23h50m-106-11h26l26 26h54" stroke="#7fc2bb" strokeWidth="3" />
          {[75, 229].map((y) => (
            <g key={y}>
              {Array.from({ length: 15 }, (_, index) => (
                <circle key={index} cx={127 + index * 19} cy={y} r="5" stroke="#edcf93" strokeWidth="3" fill="#164356" />
              ))}
            </g>
          ))}
          <rect x="74" y="123" width="72" height="60" rx="7" fill="#c6dce7" stroke="#eef8ff" strokeWidth="3" />
          <rect x="74" y="133" width="12" height="40" rx="4" fill="#3b6379" />
          {[0, 90, 180, 270].map((angle) => (
            <path key={angle} transform={`rotate(${angle} 260 152)`} d="M223 101h74" stroke="#c4d3da" strokeWidth="18" strokeDasharray="4 4" />
          ))}
          <rect x="211" y="103" width="98" height="98" rx="8" fill="#142f43" stroke="#91b7bf" strokeWidth="2" />
          <circle cx="224" cy="116" r="3" fill="#99c5cd" />
          <text x="260" y="158" fontSize="18" textAnchor="middle" fill="#e5f7fc" fontFamily="monospace">STM32</text>
          <rect x="365" y="125" width="32" height="55" rx="5" fill="#123849" />
          {[134, 146, 158, 170].map((y) => (
            <path key={y} d={`M375 ${y}h12`} stroke="#f2d79e" strokeWidth="5" />
          ))}
          <circle cx="172" cy="151" r="6" fill="#73f0be" />
        </g>
      </svg>
    ),
  },
  {
    id: "piano",
    category: "preview",
    className: "product-card--piano",
    model: "PK-51",
    availability: "交互预览",
    title: "口袋电子琴",
    description: "编曲与协议交互预览；硬件协议尚未接入，生产构建默认关闭入口。",
    features: [
      { icon: <Music2 size={14} />, label: "曲谱编辑" },
      { icon: <Keyboard size={14} />, label: "琴键配调" },
      { icon: <Upload size={14} />, label: "写曲流程" },
    ],
    actionLabel: "进入电子琴交互预览",
    keywords: "piano keynest pk-51 口袋电子琴 编曲 琴键 预览",
    visual: (
      <svg viewBox="0 0 520 300" aria-hidden="true">
        <defs>
          <linearGradient id="hubPianoBody" x1="0" y1="0" x2="1" y2="1">
            <stop offset="0" stopColor="#fff8f2" />
            <stop offset="0.52" stopColor="#ffd9cc" />
            <stop offset="1" stopColor="#eaa08f" />
          </linearGradient>
          <linearGradient id="hubPianoScreen" x1="0" y1="0" x2="1" y2="1">
            <stop offset="0" stopColor="#27344b" />
            <stop offset="1" stopColor="#111827" />
          </linearGradient>
          <filter id="hubPianoShadow" x="-30%" y="-40%" width="160%" height="190%">
            <feDropShadow dx="0" dy="18" stdDeviation="15" floodColor="#8d5362" floodOpacity=".2" />
          </filter>
        </defs>
        <ellipse cx="260" cy="262" rx="190" ry="18" fill="#9b6b7c" opacity=".13" />
        <g filter="url(#hubPianoShadow)">
          <rect x="52" y="47" width="416" height="205" rx="47" fill="url(#hubPianoBody)" stroke="#fff" strokeWidth="5" />
          <path d="M78 69h364" stroke="#fff" strokeWidth="7" strokeLinecap="round" opacity=".58" />
          <g fill="#bc756b" opacity=".72">
            {Array.from({ length: 18 }, (_, index) => (
              <circle key={index} cx={96 + (index % 6) * 13} cy={90 + Math.floor(index / 6) * 13} r="3.4" />
            ))}
          </g>
          <rect x="237" y="75" width="95" height="43" rx="12" fill="url(#hubPianoScreen)" />
          <path d="M254 96h16l7-9 10 18 8-9h20" fill="none" stroke="#66e0c6" strokeWidth="3" strokeLinecap="round" strokeLinejoin="round" />
          <circle cx="390" cy="94" r="12" fill="#ff755f" stroke="#fff" strokeWidth="3" />
          <circle cx="424" cy="94" r="12" fill="#7388ff" stroke="#fff" strokeWidth="3" />
          <g>
            {Array.from({ length: 8 }, (_, index) => (
              <g key={index}>
                <rect x={77 + index * 46} y="143" width="42" height="82" rx="8" fill="#fff" stroke="#d7cbd1" strokeWidth="2" />
                <rect x={88 + index * 46} y="153" width="20" height="9" rx="4.5" fill={index < 4 ? "#ff917b" : "#758aff"} opacity=".82" />
              </g>
            ))}
          </g>
        </g>
      </svg>
    ),
  },
];

const productMap = new Map<ProductId, ProductCardItem>(productItems.map((item) => [item.id, item]));

export function ProductHome({
  safetyState,
  safetyError,
  pianoPreviewEnabled,
  launching,
  resolvedTheme,
  personalization,
  personalizationPersisted,
  onPersonalizationChange,
  onRetrySafety,
  onOpenQuickSwitcher,
  onOpenProduct,
}: ProductHomeProps) {
  const [showPersonalization, setShowPersonalization] = useState(false);
  const [category, setCategory] = useState<ProductCategory>("all");
  const [search, setSearch] = useState("");
  const monitor = usePcMonitor();

  const safetyLabel = safetyState === "checking"
    ? "安全检查中"
    : safetyState === "error"
      ? "安全检查失败"
      : "本机工作区";

  const recentItems = useMemo(
    () => personalization.recentProducts
      .filter((id) => id !== "piano" || pianoPreviewEnabled)
      .map((id) => productMap.get(id))
      .filter((item): item is ProductCardItem => Boolean(item)),
    [personalization.recentProducts, pianoPreviewEnabled],
  );

  const visibleItems = useMemo(() => {
    const query = search.trim().toLowerCase();
    return productItems.filter((item) => {
      if (category !== "all" && item.category !== category) return false;
      if (!query) return true;
      return item.title.toLowerCase().includes(query)
        || item.model.toLowerCase().includes(query)
        || item.description.toLowerCase().includes(query)
        || item.keywords.includes(query);
    });
  }, [category, search]);

  const toggleTheme = (): void => {
    onPersonalizationChange({
      ...personalization,
      themeMode: resolvedTheme === "dark" ? "light" : "dark",
    });
  };

  return (
    <div className={`product-hub${launching ? " is-launching" : ""}`}>
      <div className="ambient ambient--one" />
      <div className="ambient ambient--two" />
      <div className="ambient ambient--three" />

      <LiquidGlass as="header" className="product-hub__topbar glass-panel">
        <div className="product-hub__brand">
          <span className="product-hub__brand-mark" aria-hidden="true">
            <Boxes size={24} strokeWidth={2.1} />
          </span>
          <span>
            <strong>设备控制中心</strong>
          </span>
        </div>
        <div className="product-hub__actions">
          <button
            className="secondary-button product-hub__shortcut"
            type="button"
            disabled={safetyState !== "ready" || Boolean(launching)}
            title="快速切换产品或工作台（Ctrl + K）"
            onClick={onOpenQuickSwitcher}
          >
            <Command size={15} />
            <span>快速跳转</span>
            <kbd>Ctrl K</kbd>
          </button>
          <BackgroundButton />
          <div className="product-hub__status" role="status" aria-label="产品库状态">
            <span className={`local-status is-${safetyState}`}><i />{safetyLabel}</span>
          </div>
          <button
            className="icon-button"
            type="button"
            aria-label={resolvedTheme === "dark" ? "切换为浅色外观" : "切换为深色外观"}
            title={resolvedTheme === "dark" ? "切换为浅色外观" : "切换为深色外观"}
            onClick={toggleTheme}
          >
            {resolvedTheme === "dark" ? <Sun size={17} /> : <Moon size={17} />}
          </button>
          <button
            className="secondary-button"
            type="button"
            disabled={Boolean(launching)}
            aria-controls="product-home-content"
            onClick={() => setShowPersonalization((value) => !value)}
          >
            {showPersonalization ? <ArrowLeft size={17} /> : <Sparkles size={17} />}
            {showPersonalization ? "返回产品库" : "个性设置"}
          </button>
        </div>
      </LiquidGlass>

      <main className="product-home" id="product-home-content">
        {showPersonalization ? (
          <PersonalizationPage
            settings={personalization}
            persisted={personalizationPersisted}
            onChange={onPersonalizationChange}
          />
        ) : (
          <>
            <section className="product-home__hero" aria-labelledby="product-home-title">
              <div className="product-home__intro">
                <span className="section-kicker">产品库</span>
                <h1 id="product-home-title">选择产品，开始控制</h1>
                <p>从机器人与电机驱动到桌面嵌入式小摆件，在同一个控制中心快速进入对应工作台。</p>
              </div>
              {recentItems.length > 0 && (
                <nav className="product-recent" aria-label="最近使用的产品">
                  <span className="product-recent__label"><Clock size={13} />最近使用</span>
                  <div className="product-recent__list">
                    {recentItems.map((item) => (
                      <button
                        key={item.id}
                        type="button"
                        className="product-recent__chip"
                        disabled={safetyState !== "ready" || Boolean(launching)}
                        onClick={() => onOpenProduct(item.id)}
                      >
                        <strong>{item.title}</strong>
                        <small>{item.model}</small>
                        <ArrowRight size={14} />
                      </button>
                    ))}
                  </div>
                </nav>
              )}
            </section>

            {safetyState === "error" && (
              <section className="product-safety-error" id="product-safety-error" role="alert">
                <AlertTriangle size={21} />
                <div>
                  <strong>启动安全检查失败，产品入口已锁定</strong>
                  <span>无法确认并清理后端遗留设备会话：{safetyError ?? "未知错误"}。请先准备物理断电，再重试安全清理。</span>
                </div>
                <button type="button" onClick={onRetrySafety}><RefreshCw size={15} />重试安全清理</button>
              </section>
            )}

            <section className="product-catalog" aria-labelledby="available-products-title">
              <div className="product-catalog__toolbar">
                <div className="product-section-heading">
                  <div>
                    <h2 id="available-products-title">已接入产品</h2>
                  </div>
                  <span>7 个设备工作台 · 1 个通用工具{pianoPreviewEnabled ? " · 1 个交互预览" : ""}</span>
                </div>

                <div className="product-filter-bar">
                  <div className="product-filter-tabs" role="tablist" aria-label="产品分类">
                    {([
                      ["all", "全部"],
                      ["workbench", "设备工作台"],
                      ["tool", "通用工具"],
                      ["preview", "交互预览"],
                    ] as const).map(([key, label]) => (
                      <button
                        key={key}
                        type="button"
                        role="tab"
                        aria-selected={category === key}
                        className={category === key ? "is-active" : ""}
                        onClick={() => setCategory(key)}
                      >
                        {label}
                      </button>
                    ))}
                  </div>
                  <div className="product-search">
                    <Search size={15} aria-hidden="true" />
                    <input
                      type="search"
                      aria-label="筛选产品"
                      placeholder="搜索产品、芯片或协议…"
                      value={search}
                      onChange={(event) => setSearch(event.target.value)}
                    />
                    {search && (
                      <button type="button" aria-label="清空搜索" onClick={() => setSearch("")}>
                        <X size={14} />
                      </button>
                    )}
                  </div>
                </div>
              </div>

              {visibleItems.length === 0 ? (
                <div className="product-catalog__empty glass-card">
                  <strong>未找到匹配的产品</strong>
                  <p>试试清空搜索词或切换回「全部」分类。</p>
                  <button
                    type="button"
                    className="secondary-button"
                    onClick={() => { setCategory("all"); setSearch(""); }}
                  >
                    显示全部产品
                  </button>
                </div>
              ) : (
                <div className="product-catalog__layout">
                  {visibleItems.map((item) => {
                    const isPianoLocked = item.id === "piano" && !pianoPreviewEnabled;
                    const disabled = isPianoLocked || safetyState !== "ready" || Boolean(launching);
                    const isLaunching = launching === item.id;
                    const petMonitorActive = item.id === "pet" && monitor.running;
                    const actionText = isLaunching
                      ? (item.launchingLabel ?? "正在打开工作台…")
                      : safetyState === "checking"
                        ? "正在准备设备会话…"
                        : safetyState === "error"
                          ? "等待安全检查通过"
                          : isPianoLocked
                            ? "协议未接入 · 生产入口关闭"
                            : item.actionLabel;

                    return (
                      <button
                        key={item.id}
                        type="button"
                        className={`product-card ${item.className ?? ""} glass-card liquid-card is-${safetyState}${isLaunching ? " is-launching" : ""}`.trim()}
                        disabled={disabled}
                        aria-describedby={safetyState === "error" ? "product-safety-error" : undefined}
                        title={isPianoLocked
                          ? "生产构建默认关闭未接入硬件协议的预览"
                          : safetyState === "ready"
                            ? item.actionLabel
                            : "等待启动安全检查通过"}
                        onClick={() => onOpenProduct(item.id)}
                      >
                        <span className="product-card__visual" aria-hidden="true">
                          <span className="product-card__model">{item.model}</span>
                          {petMonitorActive && (
                            <span className="product-card__live-tag">
                              <i />监控运行中
                            </span>
                          )}
                          {item.visual}
                        </span>
                        <span className="product-card__body">
                          <span className="product-card__meta">
                            <span className="product-available"><i />{item.availability}</span>
                          </span>
                          <span className="product-card__title">
                            <strong>{item.title}</strong>
                          </span>
                          <span className="product-card__description">{item.description}</span>
                          <span className="product-card__features">
                            {item.features.map((feature) => (
                              <span key={feature.label}>{feature.icon}{feature.label}</span>
                            ))}
                          </span>
                          <span className="product-card__action">
                            <strong>{actionText}</strong>
                            {!isPianoLocked && safetyState === "ready"
                              ? <ArrowRight size={19} />
                              : isPianoLocked
                                ? <Cpu size={18} />
                                : <ShieldCheck size={18} />}
                          </span>
                        </span>
                      </button>
                    );
                  })}
                </div>
              )}
            </section>
          </>
        )}
      </main>

      <footer className="product-hub__footer">
        <span><ShieldCheck size={15} />安全检查通过后可进入设备工作台 · 按 Ctrl + K 可随时快速切换</span>
      </footer>
    </div>
  );
}
