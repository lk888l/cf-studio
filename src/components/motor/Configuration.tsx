import { useState } from "react";
import { BookOpen, Check, Database, HardDrive, RefreshCw, Route, Settings2, Wrench } from "lucide-react";
import {
  calibrationStates,
  canConfigure,
  hex,
  mapEntries,
  numeric,
  objects,
  type Pdo,
  pdoChange,
  type Service,
  type Snapshot,
  wireBytes,
} from "../../lib/foc";
import { LiquidGlass } from "../LiquidGlass";
import type { Ask, Run } from "./useMotor";
import "./Configuration.css";

export type ConfigProps = {
  view: Snapshot | null;
  busy: boolean;
  run: Run;
  ask: Ask;
};
type Field = (typeof objects)[number];
const choices = ["常用设置", "通信", "MIT", "诊断", "完整字典"];
const nodeRates: Record<string, number[]> = {
  "2001:02": [125000, 250000, 500000, 1000000],
  "2001:03": [1000000, 2000000, 4000000, 5000000, 8000000],
};
export function Parameters({ view, busy, run, ask }: ConfigProps) {
  const [group, setGroup] = useState("常用设置"),
    [search, setSearch] = useState(""),
    [page, setPage] = useState(0);
  const [values, setValues] = useState<Record<string, number>>({}),
    [draft, setDraft] = useState<Record<string, string>>({});
  const query = search.trim().toLowerCase().replace(/^0x/, "");
  const fields = objects.filter((item) =>
    query
      ? `${item.address} ${item.title} ${item.name}`.toLowerCase().includes(query)
      : group === "完整字典" ||
        (group === "常用设置"
          ? item.editable && (item.group === "驱动" || item.index === 0x2001)
          : group === "诊断"
            ? item.group === "诊断" || (!item.writable && item.index >= 0x2100)
            : item.group === group),
  );
  const visible = fields.slice(page * 12, (page + 1) * 12),
    canRead = !!view && !view.reset && view.phase === "idle" && !busy;
  const read = async (list: Field[]) => {
    const result = await run({
      kind: "read",
      addresses: list.map((item) => [item.index, item.sub]),
    });
    if (result && result.length === list.length)
      setValues((prev) => ({
        ...prev,
        ...Object.fromEntries(result.map((value, index) => [list[index]!.address, value])),
      }));
  };
  const write = (field: Field, value: number | null) => {
    if (value === null) return;
    const apply = async () => {
      const actual = await run(
        { kind: "write", index: field.index, sub: field.sub, value },
        `已写入并读回 ${field.address}。`,
      );
      if (actual !== undefined) {
        setValues((old) => ({ ...old, [field.address]: actual }));
        setDraft((old) => ({ ...old, [field.address]: "" }));
      }
    };
    if (field.address === "1003:00") {
      ask("清除错误历史", "将删除设备上记录的全部错误历史。", () => void apply());
    } else void apply();
  };
  return (
    <LiquidGlass as="section" variant="panel" className="glass-card motor-card">
      <div className="motor-section-heading">
        <h2><Database size={18} />SDO 对象</h2>
        <button type="button" className="primary-button" disabled={!canRead || !visible.length} onClick={() => void read(visible)}>
          <RefreshCw size={14} />读取本页
        </button>
      </div>
      <p>先读取设备值，再逐项写入 RAM。节点 ID、速率、基准电流和 Kt 需保存到 Flash 并重启后生效。</p>
      <div className="motor-filters">
        <div className="motor-segment">
          {choices.map((choice) => (
            <button
              type="button"
              key={choice}
              aria-pressed={!query && group === choice}
              onClick={() => {
                setGroup(choice);
                setSearch("");
                setPage(0);
              }}
            >
              {choice}
            </button>
          ))}
        </div>
        <input
          type="search"
          aria-label="搜索对象字典"
          placeholder="搜索索引、中文或对象名"
          value={search}
          onChange={(event) => {
            setSearch(event.target.value);
            setPage(0);
          }}
        />
      </div>
      <div className="motor-table-wrap">
        <table className="motor-table">
          <thead>
            <tr>
              <th>地址 / 类型</th>
              <th>对象</th>
              <th>设备值</th>
              <th>新值</th>
              <th>操作</th>
            </tr>
          </thead>
          <tbody>
            {visible.map((field) => {
              const rates = nodeRates[field.address],
                text = draft[field.address] ?? "",
                candidate = numeric(text),
                input = (value: string) => setDraft({ ...draft, [field.address]: value });
              return (
                <tr key={field.address}>
                  <td>
                    <code>{field.address}</code>
                    <small>{field.scalar}</small>
                  </td>
                  <td>
                    {field.title}
                    {field.name !== field.title && <small>{field.name}</small>}
                  </td>
                  <td>
                    <code>{values[field.address] ?? "—"}</code>
                  </td>
                  <td>
                    {field.editable ? (
                      rates ? (
                        <select
                          value={text}
                          disabled={busy}
                          aria-label={`${field.address} 新值`}
                          onChange={(event) => input(event.target.value)}
                        >
                          <option value="">选择速率</option>
                          {rates.map((rate) => (
                            <option key={rate} value={rate}>
                              {rate}
                            </option>
                          ))}
                        </select>
                      ) : (
                        <input
                          aria-label={`${field.address} 新值`}
                          disabled={busy}
                          value={text}
                          placeholder={`默认 ${field.initial}`}
                          onChange={(event) => input(event.target.value)}
                        />
                      )
                    ) : (
                      <small>{field.writable ? "专用流程" : "只读"}</small>
                    )}
                  </td>
                  <td>
                    <div className="motor-buttons">
                      <button
                        type="button"
                        className="small-action"
                        disabled={!canRead}
                        aria-label={`读取 ${field.address}`}
                        onClick={() => void read([field])}
                      >
                        读取
                      </button>
                      {field.editable && (
                        <button
                          type="button"
                          className="small-action"
                          disabled={
                            busy ||
                            !canConfigure(view) ||
                            values[field.address] === undefined ||
                            candidate === null ||
                            candidate === values[field.address] ||
                            (field.address === "1003:00" && candidate !== 0)
                          }
                          title={values[field.address] === undefined ? "请先读取设备值" : "写入 RAM 并读回核对"}
                          aria-label={`写入 ${field.address}`}
                          onClick={() => write(field, candidate)}
                        >
                          写入
                        </button>
                      )}
                    </div>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
        {!visible.length && <p>没有匹配的对象。</p>}
      </div>
      <div className="motor-table-footer">
        <span>
          {fields.length} 项 · 第 {page + 1} / {Math.max(1, Math.ceil(fields.length / 12))} 页
        </span>
        <button type="button" className="small-action" disabled={page === 0} onClick={() => setPage(page - 1)}>
          上一页
        </button>
        <button type="button" className="small-action" disabled={(page + 1) * 12 >= fields.length} onClick={() => setPage(page + 1)}>
          下一页
        </button>
      </div>
    </LiquidGlass>
  );
}

const slotLabel = (slot: number) => `${slot <= 4 ? "R" : "T"}PDO${((slot - 1) % 4) + 1}`;
export function PdoEditor({ view, busy, run }: Omit<ConfigProps, "ask">) {
  const [slot, setSlot] = useState(1),
    [loaded, setLoaded] = useState<Pdo | null>(null),
    [cob, setCob] = useState(""),
    [enabled, setEnabled] = useState(false);
  const [type, setType] = useState(""),
    [timer, setTimer] = useState(""),
    [inhibit, setInhibit] = useState(""),
    [words, setWords] = useState("");
  const show = (config: Pdo) => {
    setLoaded(config);
    setCob(`0x${hex(config.cob & 2047, 3)}`);
    setEnabled(!(config.cob >>> 31));
    setType(String(config.transmission));
    setTimer(String(config.timer_ms));
    setInhibit(String(config.inhibit));
    setWords(config.entries.map((word) => hex(word, 8)).join("\n"));
  };
  const canRead = !!view && !view.reset && !busy && view.phase === "idle";
  const read = async (number: number) => {
    const config = await run({ kind: "read_pdo", slot: number });
    if (config) show(config);
    else setLoaded(null);
  };
  const entries = mapEntries(words, slot);
  const size = entries?.reduce((sum, word) => sum + (word & 255) / 8, 0) ?? 0;
  const { config, issue } = pdoChange(loaded, { cob, enabled, type, timer, inhibit, entries });
  const save = async () => {
    if (!config) return;
    const ok = await run({ kind: "write_pdo", config }, "映射与通信参数已写入并读回。");
    if (ok !== undefined) show(config);
    else setLoaded(null);
  };
  return (
    <LiquidGlass as="section" variant="panel" className="glass-card motor-card">
      <div className="motor-section-heading">
        <h2><Route size={18} />映射与通信</h2>
        <button type="button" className="secondary-button" disabled={!canRead} onClick={() => void read(slot)}>
          <RefreshCw size={15} />{loaded ? "重新读取" : "读取"} {slotLabel(slot)}
        </button>
      </div>
      <p>空闲时点选槽位即可读取。应用前请核对总线上的 COB-ID，修改仅写入 RAM。</p>
      <div className="motor-slots motor-segment">
        {Array.from({ length: 8 }, (_, index) => index + 1).map((number) => (
          <button
            type="button"
            key={number}
            disabled={busy}
            aria-pressed={slot === number}
            onClick={() => {
              if (slot === number && loaded) return;
              setSlot(number);
              setLoaded(null);
              setEnabled(false);
              setType("");
              setTimer("");
              setInhibit("");
              setWords("");
              setCob("");
              if (canRead) void read(number);
            }}
          >
            {slotLabel(number)}
          </button>
        ))}
      </div>
      <fieldset className="motor-pdo-form" disabled={!loaded || busy || !canConfigure(view)}>
        <legend>
          {slotLabel(slot)} · {slot <= 4 ? "主站 → 驱动" : "驱动 → 主站"} · {loaded ? "已读取" : "待读取"}
        </legend>
        <div className="motor-fields">
          <label>
            COB-ID
            <input value={cob} onChange={(event) => setCob(event.target.value)} />
          </label>
          <label>
            类型 · 0–240 / 254–255
            <input value={type} onChange={(event) => setType(event.target.value)} />
          </label>
          <label>
            {slot <= 4 ? "接收超时" : "事件定时"} · ms
            <input value={timer} onChange={(event) => setTimer(event.target.value)} />
          </label>
          {slot > 4 && (
            <label>
              抑制 · 100 µs
              <input value={inhibit} onChange={(event) => setInhibit(event.target.value)} />
            </label>
          )}
        </div>
        <label className="motor-check">
          <input type="checkbox" checked={enabled} onChange={(event) => setEnabled(event.target.checked)} />
          启用此 PDO（清除 bit31）
        </label>
        <div className="motor-fields">
          <label>
            映射顺序 · 每行一个 32 位十六进制值
            <textarea
              rows={6}
              spellCheck={false}
              placeholder="60FF0020"
              value={words}
              onChange={(event) => setWords(event.target.value)}
            />
          </label>
          <div>
            <label>
              追加映射对象
              <select value="" onChange={(event) => setWords([words.trim(), event.target.value].filter(Boolean).join("\n"))}>
                <option value="">选择字段以追加</option>
                {objects
                  .filter((item) => item.mappable && (slot > 4 || item.writable))
                  .map((item) => (
                    <option
                      key={item.address}
                      value={`${hex(item.index)}${hex(item.sub, 2)}${hex(Number(item.scalar.slice(1)), 2)}`}
                    >
                      {item.address} · {item.name}
                    </option>
                  ))}
              </select>
            </label>
            <p>
              {entries
                ? `${entries.length}/16 项 · ${size} B 有效 · ${wireBytes(size)} B 线上 · ${size > 8 ? "FD+BRS" : "经典 CAN"}`
                : "映射无效"}
            </p>
          </div>
        </div>
        {issue && <p className="motor-warn" role="alert">{issue}</p>}
        <button type="button" className="primary-button" disabled={!config} onClick={() => void save()}>
          <Check size={15} />
          应用到 RAM
        </button>
      </fieldset>
      <div className="motor-service">
        <div>
          <h3><BookOpen size={16} />压缩 MIT 格式</h3>
          <p>仅切换 2004:01，不使能电机。启用前须有唯一的两字映射，改 RPDO 前先关闭压缩格式。</p>
        </div>
        <div className="motor-buttons">
          {[false, true].map((on) => (
            <button
              type="button"
              className="secondary-button"
              key={String(on)}
              disabled={busy || !canConfigure(view)}
              onClick={() => void run({ kind: "packed", on }, `已${on ? "启用" : "关闭"}压缩 MIT 格式。`)}
            >
              {on ? "启用" : "关闭"}压缩格式
            </button>
          ))}
        </div>
      </div>
    </LiquidGlass>
  );
}

const services: [Service, string, string][] = [
  [
    "calibrate",
    "电角校准",
    "电机会通电并正反转。请固定电机、清空转动范围，并备好物理急停。成功后需单独保存。",
  ],
  ["slow_scan", "正反慢扫描", "需已有有效校准；电机会正反扫描约 202 秒。不会自动拟合或写 Flash。"],
  ["compensation_on", "开启周期补偿", "启用 RAM 中的角度周期电流补偿；只适用于匹配的电机与编码器安装。"],
  ["compensation_off", "关闭周期补偿", "仅关闭本次上电的周期补偿。"],
  [
    "reset_fault",
    "故障复位",
    "先排除故障或非法 PDO 的原因。发送 bit7 上升沿，再清零，核对状态和故障码；不会重新使能。",
  ],
  ["save", "保存到 Flash", "将当前通信、PDO、运动限值及校准保存到非易失存储器。不保存运动目标或 MIT 量程。"],
  [
    "restore",
    "恢复出厂配置",
    "将默认值写入下次启动配置，已保存的电角校准会丢失；重启后回到 Node 1 和 1M / 5M。",
  ],
  [
    "reset_communication",
    "NMT 复位通信",
    "此固件收到 Reset Communication 也会整机重启，未保存参数和累计圈数会丢失。请按已保存的节点号和速率重新连接。",
  ],
  ["reboot", "重启节点", "未保存设置会丢失。节点号或速率可能改变，请释放旧会话并用新参数连接。"],
];
export function Maintenance({ view, busy, run, ask }: ConfigProps) {
  const [result, setResult] = useState<number[] | null>(null);
  const sample = view?.feedback;
  const perform = (command: Service, name: string, description: string) => {
    const send = () => {
      if (command === "calibrate" || command === "slow_scan") setResult(null);
      void run(
        { kind: "service", command },
        command === "reboot" || command === "reset_communication"
          ? "已发送定向复位，请重新连接。"
          : `已发送${name}命令。`,
      );
    };
    if (command === "compensation_on" || command === "compensation_off" || command === "reset_fault") {
      send();
    } else ask(name, description, send);
  };
  return (
    <>
      <LiquidGlass as="section" variant="panel" className="glass-card motor-card motor-calibration">
        <h2><Settings2 size={18} />校准与故障</h2>
        <div className="motor-route">
          <span>校准 · {sample ? (calibrationStates[sample.calibration] ?? "未知") : "—"}</span>
          <span>故障码 · {sample ? `0x${hex(sample.fault)}` : "—"}</span>
        </div>
        <button
          type="button"
          className="secondary-button"
          disabled={!view || view.reset || busy || view.phase !== "idle"}
          onClick={() =>
            void run({
              kind: "read",
              addresses: [
                [0x2100, 3],
                [0x2100, 4],
                [0x2100, 5],
                [0x2100, 6],
                [0x2100, 7],
                [0x2100, 10],
              ],
            }).then((values) => {
              if (values) setResult(values);
            })
          }
        >
          <RefreshCw size={14} />读取校准结果
        </button>
        <p>校准中可随时点击「立即关桥」。Halt 暂停时仍使能，拔掉 CAN 线无法保证停机。</p>
        {result && (
          <div className="motor-readout">
            极对数 {result[0]} · 方向 {result[1]} · 偏置 {result[2]?.toFixed(5)} rad · 电流配置{" "}
            {result[3]?.toFixed(3)} A · Kt {result[4]?.toFixed(4)} Nm/A · ISR 峰值 {result[5]} cycles
          </div>
        )}
      </LiquidGlass>
      <div className="motor-two">
        {[services.slice(0, 5), services.slice(5)].map((group, index) => (
          <LiquidGlass as="section" variant="panel" className="glass-card motor-card" key={group[0]?.[0]}>
            <h2>{index ? <><HardDrive size={18} />存储与复位</> : <><Wrench size={18} />维护操作</>}</h2>
            {group.map(([command, name, description]) => {
              const fault =
                command === "reset_fault" &&
                !!view &&
                !view.reset &&
                view.phase === "idle" &&
                view.age_ms < 1000 &&
                !view.io_error &&
                [8, 0x40].includes(view.feedback.status & 0x6f) &&
                ![1, 2, 3].includes(view.feedback.calibration);
              return (
                <div className="motor-service" key={command}>
                  <p>{description}</p>
                  <button
                    type="button"
                    className={command === "restore" ? "danger-button" : "secondary-button"}
                    disabled={
                      busy ||
                      !(command === "reset_fault" ? fault : canConfigure(view)) ||
                      (command === "slow_scan" && sample?.calibration !== 4)
                    }
                    onClick={() => perform(command, name, description)}
                  >
                    {name}
                  </button>
                </div>
              );
            })}
          </LiquidGlass>
        ))}
      </div>
    </>
  );
}
