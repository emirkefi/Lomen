import React, { useRef, useState } from "react";
import type { FanCurvePoint } from "../../../shared/protocol/ts/protocol";

interface FanCurveEditorProps {
  points: FanCurvePoint[];
  currentTempC: number;
  currentDutyPct: number;
  accentColor: string;
  disabled?: boolean;
  onChange: (nextPoints: FanCurvePoint[]) => void;
}

const MIN_TEMP = 30;
const MAX_TEMP = 95;
const WIDTH = 620;
const HEIGHT = 260;
const PAD_L = 44;
const PAD_R = 20;
const PAD_T = 18;
const PAD_B = 34;

export const FanCurveEditor: React.FC<FanCurveEditorProps> = ({
  points,
  currentTempC,
  currentDutyPct,
  accentColor,
  disabled = false,
  onChange,
}) => {
  const svgRef = useRef<SVGSVGElement | null>(null);
  const [dragIdx, setDragIdx] = useState<number | null>(null);

  const plotW = WIDTH - PAD_L - PAD_R;
  const plotH = HEIGHT - PAD_T - PAD_B;

  const tempToX = (t: number) => PAD_L + ((t - MIN_TEMP) / (MAX_TEMP - MIN_TEMP)) * plotW;
  const dutyToY = (d: number) => PAD_T + (1 - d / 100) * plotH;

  const sorted = [...points].sort((a, b) => a.temp_c - b.temp_c);

  const handlePointerMove = (e: React.PointerEvent<SVGSVGElement>) => {
    if (dragIdx === null || disabled || !svgRef.current) return;
    const rect = svgRef.current.getBoundingClientRect();
    const sx = ((e.clientX - rect.left) / rect.width) * WIDTH;
    const sy = ((e.clientY - rect.top) / rect.height) * HEIGHT;

    let nextTemp = Math.round(MIN_TEMP + ((sx - PAD_L) / plotW) * (MAX_TEMP - MIN_TEMP));
    let nextDuty = Math.round((1 - (sy - PAD_T) / plotH) * 100);

    // Constrain X between neighbor points so curve stays monotonic
    const prevTemp = dragIdx > 0 ? sorted[dragIdx - 1].temp_c + 3 : MIN_TEMP;
    const afterTemp = dragIdx < sorted.length - 1 ? sorted[dragIdx + 1].temp_c - 3 : MAX_TEMP;
    nextTemp = Math.max(prevTemp, Math.min(afterTemp, nextTemp));
    nextDuty = Math.max(0, Math.min(100, nextDuty));

    const updated = sorted.map((p, i) =>
      i === dragIdx ? { temp_c: nextTemp, duty_pct: nextDuty } : p
    );
    onChange(updated);
  };

  const pathD = sorted
    .map((p, i) => `${i === 0 ? "M" : "L"}${tempToX(p.temp_c).toFixed(1)},${dutyToY(p.duty_pct).toFixed(1)}`)
    .join(" ");

  const areaD =
    sorted.length > 0
      ? `${pathD} L${tempToX(sorted[sorted.length - 1].temp_c).toFixed(1)},${PAD_T + plotH} L${tempToX(sorted[0].temp_c).toFixed(1)},${PAD_T + plotH} Z`
      : "";

  const liveX = tempToX(Math.max(MIN_TEMP, Math.min(MAX_TEMP, currentTempC)));
  const liveY = dutyToY(Math.max(0, Math.min(100, currentDutyPct)));

  return (
    <svg
      ref={svgRef}
      viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
      onPointerMove={handlePointerMove}
      onPointerUp={() => setDragIdx(null)}
      onPointerLeave={() => setDragIdx(null)}
      style={{
        width: "100%",
        height: 270,
        display: "block",
        cursor: dragIdx !== null ? "grabbing" : "default",
        opacity: disabled ? 0.5 : 1,
        touchAction: "none",
      }}
    >
      <defs>
        <linearGradient id="curveFill" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor={accentColor} stopOpacity="0.28" />
          <stop offset="100%" stopColor={accentColor} stopOpacity="0.02" />
        </linearGradient>
      </defs>

      {/* Horizontal Duty Grid */}
      {[0, 25, 50, 75, 100].map((d) => {
        const y = dutyToY(d);
        return (
          <g key={d}>
            <line x1={PAD_L} x2={WIDTH - PAD_R} y1={y} y2={y} stroke="rgba(255,255,255,0.07)" />
            <text
              x={PAD_L - 8}
              y={y + 3.5}
              textAnchor="end"
              fill="#64748b"
              fontSize="10"
              fontFamily="JetBrains Mono, monospace"
            >
              {d}%
            </text>
          </g>
        );
      })}

      {/* Vertical Temp Grid */}
      {[30, 45, 60, 75, 90].map((t) => {
        const x = tempToX(t);
        return (
          <g key={t}>
            <line x1={x} x2={x} y1={PAD_T} y2={PAD_T + plotH} stroke="rgba(255,255,255,0.06)" />
            <text
              x={x}
              y={HEIGHT - 10}
              textAnchor="middle"
              fill="#64748b"
              fontSize="10"
              fontFamily="JetBrains Mono, monospace"
            >
              {t}°C
            </text>
          </g>
        );
      })}

      {/* Watchdog 92°C Safety Line */}
      <line
        x1={tempToX(92)}
        x2={tempToX(92)}
        y1={PAD_T}
        y2={PAD_T + plotH}
        stroke="rgba(225,29,72,0.55)"
        strokeDasharray="4 4"
      />
      <text
        x={tempToX(92) - 4}
        y={PAD_T + 11}
        textAnchor="end"
        fill="#fb7185"
        fontSize="9.5"
        fontFamily="JetBrains Mono, monospace"
      >
        92°C GUARD
      </text>

      {/* Filled curve + line */}
      <path d={areaD} fill="url(#curveFill)" />
      <path d={pathD} fill="none" stroke={accentColor} strokeWidth="2.8" strokeLinejoin="round" />

      {/* Live Telemetry Crosshair */}
      <line
        x1={liveX}
        x2={liveX}
        y1={PAD_T}
        y2={PAD_T + plotH}
        stroke="rgba(255,255,255,0.22)"
        strokeDasharray="3 3"
      />
      <circle cx={liveX} cy={liveY} r={5} fill="#ffffff" stroke={accentColor} strokeWidth={2} />

      {/* Draggable Control Points */}
      {sorted.map((pt, idx) => {
        const cx = tempToX(pt.temp_c);
        const cy = dutyToY(pt.duty_pct);
        const active = dragIdx === idx;
        return (
          <g
            key={idx}
            onPointerDown={(e) => {
              if (disabled) return;
              e.currentTarget.setPointerCapture(e.pointerId);
              setDragIdx(idx);
            }}
            style={{ cursor: disabled ? "not-allowed" : "grab" }}
          >
            <circle
              cx={cx}
              cy={cy}
              r={active ? 11 : 8}
              fill={accentColor}
              fillOpacity={0.22}
            />
            <circle
              cx={cx}
              cy={cy}
              r={5.5}
              fill="#0e121a"
              stroke={accentColor}
              strokeWidth={2.5}
            />
            <text
              x={cx}
              y={cy - 12}
              textAnchor="middle"
              fill="#e2e8f0"
              fontSize="10"
              fontWeight="600"
              fontFamily="JetBrains Mono, monospace"
            >
              {pt.temp_c}°/{pt.duty_pct}%
            </text>
          </g>
        );
      })}
    </svg>
  );
};
