import {
  Activity,
  ArrowRight,
  Cpu,
  Gamepad2,
  Gauge,
  Home,
  Moon,
  Music2,
  Nfc,
  PawPrint,
  Search,
  SlidersHorizontal,
  Sun,
  X,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";

import type { ProductId } from "../types";

export interface QuickActionItem {
  id: string;
  label: string;
  hint: string;
  keywords: string;
  icon: ReactNode;
  disabled?: boolean;
  onSelect: () => void;
}

interface QuickSwitcherProps {
  open: boolean;
  currentView: "products" | ProductId;
  pianoPreviewEnabled: boolean;
  safetyReady: boolean;
  resolvedTheme: "light" | "dark";
  onClose: () => void;
  onGoHome: () => void;
  onOpenProduct: (id: ProductId) => void;
  onToggleTheme: () => void;
}

export function QuickSwitcher({
  open,
  currentView,
  pianoPreviewEnabled,
  safetyReady,
  resolvedTheme,
  onClose,
  onGoHome,
  onOpenProduct,
  onToggleTheme,
}: QuickSwitcherProps) {
  const [query, setQuery] = useState("");
  const [activeIndex, setActiveIndex] = useState(0);
  const dialogRef = useRef<HTMLDialogElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  const items = useMemo<QuickActionItem[]>(() => {
    const products: Array<{ id: ProductId; label: string; hint: string; keywords: string; icon: ReactNode }> = [
      { id: "motor", label: "G431 无刷电机驱动台", hint: "USB-CAN FD · FOC 监视与 PDO", keywords: "motor foc g431 can 电机 驱动台", icon: <Activity size={17} /> },
      { id: "knob", label: "智能旋钮 Knob Studio", hint: "ESP32-S3 · FOC 力反馈与滚轮", keywords: "knob smartknob esp32 旋钮 力反馈", icon: <SlidersHorizontal size={17} /> },
      { id: "wl1", label: "WL1 轮腿小车", hint: "串口 / BLE · 调参、遥测与遥控", keywords: "wl1 robot 轮腿 小车 pid 遥测", icon: <Gauge size={17} /> },
      { id: "pet", label: "ESP32-C3 桌宠与监控", hint: "OLED 像素创作 · Wi-Fi 电脑监控", keywords: "pet esp32-c3 oled 桌宠 监控 gpu", icon: <PawPrint size={17} /> },
      { id: "sticks3", label: "StickS3 多功能终端", hint: "USB / Wi-Fi · SWD / JTAG 烧录", keywords: "sticks3 m5 swd jtag dap 无线", icon: <Cpu size={17} /> },
      { id: "gamebox", label: "GameBox 游戏机", hint: "STM32 · 按键监视与固件备份", keywords: "gamebox stm32 游戏机 按键", icon: <Gamepad2 size={17} /> },
      { id: "nfc", label: "PN532 读卡器", hint: "MIFARE 扇区读取、对比与写入", keywords: "nfc pn532 mifare 读卡器 门卡", icon: <Nfc size={17} /> },
      { id: "programmer", label: "单片机烧录器", hint: "ST-Link / SWD · 通用 STM32 烧录", keywords: "programmer st-link swd flash 烧录器", icon: <Cpu size={17} /> },
    ];
    if (pianoPreviewEnabled) {
      products.push({
        id: "piano",
        label: "口袋电子琴 KeyNest",
        hint: "PK-51 · 编曲与琴键交互预览",
        keywords: "piano keynest 电子琴 编曲 预览",
        icon: <Music2 size={17} />,
      });
    }

    const list: QuickActionItem[] = [];
    if (currentView !== "products") {
      list.push({
        id: "go-home",
        label: "返回产品库首页",
        hint: "查看全部已接入产品与个性设置",
        keywords: "home products 首页 产品库 返回",
        icon: <Home size={17} />,
        onSelect: onGoHome,
      });
    }
    for (const product of products) {
      list.push({
        id: `product-${product.id}`,
        label: product.label,
        hint: currentView === product.id ? "当前所在工作台" : product.hint,
        keywords: product.keywords,
        icon: product.icon,
        disabled: !safetyReady || currentView === product.id,
        onSelect: () => onOpenProduct(product.id),
      });
    }
    list.push({
      id: "toggle-theme",
      label: resolvedTheme === "dark" ? "切换为浅色主题" : "切换为深色主题",
      hint: "全局明暗外观即时生效",
      keywords: "theme dark light 暗色 深色 浅色 主题 外观",
      icon: resolvedTheme === "dark" ? <Sun size={17} /> : <Moon size={17} />,
      onSelect: onToggleTheme,
    });
    return list;
  }, [currentView, onGoHome, onOpenProduct, onToggleTheme, pianoPreviewEnabled, resolvedTheme, safetyReady]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return items;
    return items.filter(
      (item) =>
        item.label.toLowerCase().includes(q)
        || item.hint.toLowerCase().includes(q)
        || item.keywords.includes(q),
    );
  }, [items, query]);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    if (open) {
      setQuery("");
      setActiveIndex(0);
      if (!dialog.open) dialog.showModal();
      requestAnimationFrame(() => inputRef.current?.focus());
    } else if (dialog.open) {
      dialog.close();
    }
  }, [open]);

  useEffect(() => {
    setActiveIndex((index) => Math.min(index, Math.max(0, filtered.length - 1)));
  }, [filtered.length]);

  if (!open) return null;

  const execute = (item?: QuickActionItem): void => {
    if (!item || item.disabled) return;
    onClose();
    item.onSelect();
  };

  return (
    <dialog
      ref={dialogRef}
      className="quick-switcher"
      aria-label="快速切换工作台"
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
      onKeyDown={(event) => {
        if (event.key === "Escape") {
          event.preventDefault();
          onClose();
        }
      }}
      onClick={(event) => {
        if (event.target === dialogRef.current) onClose();
      }}
    >
      <div className="quick-switcher__search">
        <Search size={17} aria-hidden="true" />
        <input
          ref={inputRef}
          type="text"
          value={query}
          placeholder="搜索产品工作台或快捷操作…"
          aria-label="搜索产品工作台或快捷操作"
          onChange={(event) => {
            setQuery(event.target.value);
            setActiveIndex(0);
          }}
          onKeyDown={(event) => {
            if (event.key === "ArrowDown") {
              event.preventDefault();
              setActiveIndex((current) => (filtered.length ? (current + 1) % filtered.length : 0));
            } else if (event.key === "ArrowUp") {
              event.preventDefault();
              setActiveIndex((current) => (filtered.length ? (current - 1 + filtered.length) % filtered.length : 0));
            } else if (event.key === "Enter") {
              event.preventDefault();
              execute(filtered[activeIndex]);
            }
          }}
        />
        <button type="button" className="icon-button" aria-label="关闭快速切换" onClick={onClose}>
          <X size={15} />
        </button>
      </div>
      <div className="quick-switcher__list" role="listbox" aria-label="可用工作台">
        {filtered.length === 0 ? (
          <p className="quick-switcher__empty">没有匹配的工作台或操作</p>
        ) : (
          filtered.map((item, index) => (
            <button
              key={item.id}
              type="button"
              role="option"
              aria-selected={index === activeIndex}
              disabled={item.disabled}
              className={`quick-switcher__item${index === activeIndex ? " is-active" : ""}`}
              onMouseEnter={() => setActiveIndex(index)}
              onClick={() => execute(item)}
            >
              <span className="quick-switcher__icon" aria-hidden="true">{item.icon}</span>
              <span className="quick-switcher__copy">
                <strong>{item.label}</strong>
                <small>{item.hint}</small>
              </span>
              {!item.disabled && <ArrowRight size={15} aria-hidden="true" />}
            </button>
          ))
        )}
      </div>
      <footer className="quick-switcher__footer">
        <span><kbd>↑</kbd><kbd>↓</kbd> 选择 · <kbd>Enter</kbd> 打开 · <kbd>Esc</kbd> 关闭</span>
        <span>Ctrl + K</span>
      </footer>
    </dialog>
  );
}
