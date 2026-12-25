import { useId } from "react";

// Show one mechanical revolution. The full signed position stays in the telemetry strip.
export function MotorRotor({ position, stale }: { position?: number; stale: boolean }) {
  const id = useId();
  const angle = position === undefined ? null : ((position % 1) * 360 + 360) % 360;
  return (
    <figure className="motor-rotor" data-stale={stale}>
      <svg viewBox="-84 -84 168 168" fill="none" aria-hidden="true">
        <defs>
          <linearGradient id={`${id}-case`} x2=".8" y2="1">
            <stop stopColor="#506d76" />
            <stop offset=".55" stopColor="#29454f" />
            <stop offset="1" stopColor="#152f3a" />
          </linearGradient>
          <linearGradient id={`${id}-copper`} x2="0" y2="1">
            <stop stopColor="#ffcd8b" />
            <stop offset=".55" stopColor="#eb995c" />
            <stop offset="1" stopColor="#bd663d" />
          </linearGradient>
          <linearGradient id={`${id}-steel`} x2=".65" y2="1">
            <stop stopColor="#f6fffe" />
            <stop offset=".55" stopColor="#c4d9da" />
            <stop offset="1" stopColor="#90aeb4" />
          </linearGradient>
        </defs>
        {Array.from({ length: 60 }, (_, i) => (
          <path key={i} transform={`rotate(${i * 6})`} d={i % 5 ? "M0 -81v3" : "M0 -82v7"}
            stroke="currentColor" opacity={i % 5 ? .32 : .76} strokeWidth={i % 5 ? 1 : 1.6} />
        ))}
        <circle r="68" fill={`url(#${id}-case)`} stroke={`url(#${id}-steel)`} strokeWidth="4" />
        <circle r="57" stroke="#9dc6c6" strokeWidth="1.5" strokeDasharray="27 3" />
        {Array.from({ length: 12 }, (_, i) => (
          <g key={i} transform={`rotate(${i * 30})`}>
            <path d="M-10 -52Q0 -56 10 -52L7 -34H-7Z" fill={`url(#${id}-copper)`} />
            <path d="M-8 -48H8M-8 -44H8M-7 -40H7" stroke="#99533b" strokeOpacity=".68" />
            <path d="M-8 -32H8" stroke="#a6c8ca" strokeWidth="2" strokeLinecap="round" />
          </g>
        ))}
        <circle r="27" fill={`url(#${id}-steel)`} />
        <circle r="18" stroke="#65818c" />
        <circle r="11" fill={`url(#${id}-case)`} />
        {angle !== null && (
          <g transform={`rotate(${angle})`}>
            <path d="M0 -15V-27" stroke="#127a69" strokeWidth="4" strokeLinecap="round" />
            <path d="M0 -58L-6 -68H6Z" fill="#85ffe4" />
            <circle cy="-78" r="4" fill="var(--motor-accent)" />
          </g>
        )}
      </svg>
      <figcaption>
        {stale ? "上次轴角" : "单圈轴角"}
        <strong>{angle === null ? "—" : (Math.round(angle * 10) % 3600 / 10).toFixed(1)}°</strong>
      </figcaption>
    </figure>
  );
}
