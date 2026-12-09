import { commands, type GameBoxFirmwareReport_Serialize } from "../bindings";

export const GAMEBOX_APPLICATION_BYTES = 62 * 1024;
export const GAMEBOX_FLASH_BASE = 0x0800_0000;
const MAX_INSPECTION_BYTES = 16 * 1024 * 1024;

export type GameBoxFirmwareReport = GameBoxFirmwareReport_Serialize;

export const GAMEBOX_GAMES: readonly { id: string; name: string; description: string; category: "游戏" | "工具" }[] = [
  { id: "dino", name: "Dino · 小恐龙", description: "Jump / Up / Enter 开始或跳跃，速度随分数提高。", category: "游戏" },
  { id: "snake", name: "Snake · 贪吃蛇", description: "方向键转向，Enter / Jump 开始或重开；最高分掉电保存。", category: "游戏" },
  { id: "air-raid", name: "Air Raid · 空袭", description: "Up / Down 连续移动，Jump 发射，Enter 开始；三条生命。", category: "游戏" },
  { id: "tetris", name: "Tetris · 俄罗斯方块", description: "左右移动，Down 软降，Up 硬降，Jump / Func 左旋 / 右旋。", category: "游戏" },
  { id: "pong", name: "Pong 2P · 双人乒乓", description: "左玩家 Up / Down，右玩家 Jump / Func，Enter 开始或重开。", category: "游戏" },
  { id: "piano", name: "Piano · 八键钢琴", description: "八个按键对应 C4–C5，长按 Back 退出。", category: "游戏" },
  { id: "stopwatch", name: "Stopwatch · 秒表", description: "Enter / Jump 启停，Func 清零。", category: "工具" },
  { id: "countdown", name: "Countdown · 倒计时", description: "上下调分钟，左右调秒，Enter / Jump 启停，Func 恢复 05:00。", category: "工具" },
  { id: "input-lab", name: "Input Lab · 按键实验室", description: "查看实体按键事件；非游戏页长按 Func 可快速打开。", category: "工具" },
  { id: "system", name: "System · 系统信息", description: "在设备上查看固件运行状态与计数。", category: "工具" },
  { id: "adc-scope", name: "ADC Scope · 波形", description: "PA0 输入，Enter / Jump 冻结或继续；波形仅在设备屏幕显示。", category: "工具" },
  { id: "i2c-scan", name: "I2C Scan · 寻址", description: "PB8 / PB9 扫描地址，Enter / Jump 重新扫描，上下浏览结果。", category: "工具" },
];

export async function inspectGameBoxFirmware(file: File): Promise<GameBoxFirmwareReport> {
  if (!/\.bin$/i.test(file.name)) throw new Error("请选择原始 .bin 固件文件；暂不解析 ELF / HEX。");
  if (file.size > MAX_INSPECTION_BYTES) throw new Error("本地检查文件上限为 16 MiB。");
  const bytes = Array.from(new Uint8Array(await file.arrayBuffer()));
  return commands.gameboxInspectFirmware(file.name, bytes);
}
