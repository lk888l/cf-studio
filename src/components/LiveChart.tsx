import { Pause, Play } from "lucide-react";
import { useMemo, useState, type PointerEvent } from "react";

import type { TelemetrySample } from "../types";

interface LiveChartProps {
  samples: readonly TelemetrySample[];
  compact?: boolean;
}

const WIDTH = 720;
const HEIGHT = 220;
const PAD_LEFT = 46;
const PAD_RIGHT = 12;
const PAD_Y = 14;

function buildScaledPath(
  samples: readonly TelemetrySample[],
  select: (sample: TelemetrySample) => number,
  maxAbs: number,
): string {
  if (samples.length === 0) return "";
  const drawableWidth = WIDTH - PAD_LEFT - PAD_RIGHT;
  const drawableHeight = HEIGHT - PAD_Y * 2;
  return samples
    .map((sample, index) => {
      const x = PAD_LEFT + (samples.length === 1 ? drawableWidth : (index / (samples.length - 1)) * drawableWidth);
      const clamped = Math.max(-maxAbs, Math.min(maxAbs, select(sample)));
      const y = PAD_Y + ((maxAbs - clamped) / (maxAbs * 2)) * drawableHeight;
      return `${index === 0 ? "M" : "L"}${x.toFixed(2)},${y.toFixed(2)}`;
    })
    .join(" ");
}

function niceScale(peak: number): number {
  const candidates = [5, 10, 15, 20, 30, 45, 60, 90, 120, 180];
  return candidates.find((step) => step >= peak * 1.15) ?? Math.ceil(peak / 30) * 30;
}

export function LiveChart({ samples, compact = false }: LiveChartProps) {
  const [paused, setPaused] = useState(false);
  const [frozenSamples, setFrozenSamples] = useState<readonly TelemetrySample[]>([]);
  const [hoverIndex, setHoverIndex] = useState<number | null>(null);

  const source = paused ? frozenSamples : samples;
  const visible = compact ? source.slice(-90) : source;

  const { maxAbs, pitchPath, rollPath } = useMemo(() => {
    const peak = visible.reduce(
      (max, sample) => Math.max(max, Math.abs(sample.pitch), Math.abs(sample.roll)),
      0,
    );
    const scale = niceScale(peak);
    return {
      maxAbs: scale,
      pitchPath: buildScaledPath(visible, (sample) => sample.pitch, scale),
      rollPath: buildScaledPath(visible, (sample) => sample.roll, scale),
    };
  }, [visible]);

  const activeSample = hoverIndex !== null ? visible[hoverIndex] : visible.at(-1);
  const hoverX = hoverIndex !== null && visible.length > 0
    ? PAD_LEFT + (visible.length === 1
      ? WIDTH - PAD_LEFT - PAD_RIGHT
      : (hoverIndex / (visible.length - 1)) * (WIDTH - PAD_LEFT - PAD_RIGHT))
    : null;

  const togglePause = (): void => {
    setPaused((current) => {
      if (!current) setFrozenSamples(samples);
      return !current;
    });
  };

  const handlePointerMove = (event: PointerEvent<SVGSVGElement>): void => {
    if (visible.length === 0) return;
    const rect = event.currentTarget.getBoundingClientRect();
    if (rect.width <= 0) return;
    const svgX = ((event.clientX - rect.left) / rect.width) * WIDTH;
    const ratio = (svgX - PAD_LEFT) / (WIDTH - PAD_LEFT - PAD_RIGHT);
    const clamped = Math.max(0, Math.min(1, ratio));
    setHoverIndex(Math.round(clamped * (visible.length - 1)));
  };

  const ticks = [
    { y: PAD_Y, label: `+${maxAbs}°` },
    { y: HEIGHT / 2, label: "0°" },
    { y: HEIGHT - PAD_Y, label: `−${maxAbs}°` },
  ];

  return (
    <section className="live-chart" aria-label="实时姿态曲线">
      <div className="chart-toolbar">
        <div>
          <span className="section-kicker">LIVE ATTITUDE</span>
          <h3>实时姿态</h3>
        </div>
        <div className="chart-legend">
          <span><i className="legend-dot is-pitch" />俯仰 {activeSample?.pitch.toFixed(2) ?? "--"}°</span>
          <span><i className="legend-dot is-roll" />横滚 {activeSample?.roll.toFixed(2) ?? "--"}°</span>
          {!compact && visible.length > 0 && (
            <button
              type="button"
              className="chart-freeze-button"
              aria-pressed={paused}
              onClick={togglePause}
            >
              {paused ? <Play size={12} /> : <Pause size={12} />}
              {paused ? "恢复实时" : "冻结波形"}
            </button>
          )}
        </div>
      </div>
      <div className="chart-stage">
        <svg
          viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
          role="img"
          aria-label={`最近遥测样本中的俯仰角与横滚角，纵轴量程正负 ${maxAbs} 度`}
          onPointerMove={handlePointerMove}
          onPointerLeave={() => setHoverIndex(null)}
        >
          <defs>
            <linearGradient id="pitchStroke" x1="0" x2="1">
              <stop offset="0" stopColor="var(--accent)" stopOpacity=".4" />
              <stop offset="1" stopColor="var(--accent)" />
            </linearGradient>
            <linearGradient id="rollStroke" x1="0" x2="1">
              <stop offset="0" stopColor="#5fd4c7" stopOpacity=".38" />
              <stop offset="1" stopColor="#21a99a" />
            </linearGradient>
          </defs>
          {[0, 1, 2, 3, 4].map((line) => {
            const y = PAD_Y + (line / 4) * (HEIGHT - PAD_Y * 2);
            return (
              <line
                className={`chart-grid${line === 2 ? " is-zero" : ""}`}
                key={line}
                x1={PAD_LEFT}
                x2={WIDTH - PAD_RIGHT}
                y1={y}
                y2={y}
              />
            );
          })}
          {[0, 1, 2, 3, 4, 5].map((line) => {
            const x = PAD_LEFT + (line / 5) * (WIDTH - PAD_LEFT - PAD_RIGHT);
            return (
              <line
                className="chart-grid chart-grid--vertical"
                key={line}
                x1={x}
                x2={x}
                y1={PAD_Y}
                y2={HEIGHT - PAD_Y}
              />
            );
          })}
          {ticks.map((tick) => (
            <text key={tick.label} className="chart-axis-label" x={PAD_LEFT - 6} y={tick.y + 4} textAnchor="end">
              {tick.label}
            </text>
          ))}
          {pitchPath && <path className="chart-line chart-line--pitch" d={pitchPath} />}
          {rollPath && <path className="chart-line chart-line--roll" d={rollPath} />}
          {hoverX !== null && activeSample && (
            <g className="chart-crosshair">
              <line x1={hoverX} x2={hoverX} y1={PAD_Y} y2={HEIGHT - PAD_Y} />
            </g>
          )}
        </svg>
        {visible.length === 0 && <div className="chart-empty">等待新鲜姿态遥测；超过 600 ms 未更新会自动清空显示</div>}
      </div>
      <div className="chart-footer">
        <span>±{maxAbs}° 共享量程</span>
        <span>{visible.length} 个样本</span>
        <span>窗口约 {Math.max(1, Math.round(visible.length / 20))} 秒</span>
        <span className="live-indicator"><i />{paused ? "已冻结" : "20 Hz UI"}</span>
      </div>
    </section>
  );
}
