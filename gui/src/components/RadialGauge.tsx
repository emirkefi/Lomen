import React from "react";
import { useSpringValue } from "../hooks/useSpringValue";

interface RadialGaugeProps {
  value: number;
  max: number;
  unit: string;
  label: string;
  sublabel?: string;
  accentColor: string;
  reduceMotion?: boolean;
  size?: number;
}

export const RadialGauge: React.FC<RadialGaugeProps> = ({
  value,
  max,
  unit,
  label,
  sublabel,
  accentColor,
  reduceMotion = false,
  size = 148,
}) => {
  const animated = useSpringValue(value, { reduceMotion });
  const strokeWidth = 10;
  const radius = (size - strokeWidth * 2) / 2;
  const circumference = 2 * Math.PI * radius;
  const arcFraction = 0.78; // 280-degree precision cockpit arc
  const arcLength = circumference * arcFraction;
  const ratio = Math.max(0, Math.min(1, animated / max));
  const dashOffset = arcLength * (1 - ratio);

  return (
    <div
      style={{
        position: "relative",
        width: size,
        height: size,
        display: "grid",
        placeItems: "center",
      }}
    >
      <svg width={size} height={size} viewBox={`0 0 ${size} ${size}`}>
        <g transform={`rotate(130 ${size / 2} ${size / 2})`}>
          <circle
            cx={size / 2}
            cy={size / 2}
            r={radius}
            fill="none"
            stroke="rgba(255,255,255,0.07)"
            strokeWidth={strokeWidth}
            strokeDasharray={`${arcLength} ${circumference}`}
            strokeLinecap="round"
          />
          <circle
            cx={size / 2}
            cy={size / 2}
            r={radius}
            fill="none"
            stroke={accentColor}
            strokeWidth={strokeWidth}
            strokeDasharray={`${arcLength} ${circumference}`}
            strokeDashoffset={dashOffset}
            strokeLinecap="round"
            style={{
              filter: `drop-shadow(0 0 8px ${accentColor}88)`,
            }}
          />
        </g>
      </svg>

      <div
        style={{
          position: "absolute",
          display: "flex",
          flexDirection: "column",
          alignItems: "center",
          textAlign: "center",
          marginTop: 4,
        }}
      >
        <span
          className="mono"
          style={{ fontSize: 27, fontWeight: 700, lineHeight: 1.05, color: "#f8fafc" }}
        >
          {Math.round(animated)}
          <span style={{ fontSize: 13, fontWeight: 500, color: "#94a3b8", marginLeft: 2 }}>
            {unit}
          </span>
        </span>
        <span
          style={{
            fontSize: 11,
            fontWeight: 600,
            letterSpacing: "0.08em",
            textTransform: "uppercase",
            color: "#94a3b8",
            marginTop: 4,
          }}
        >
          {label}
        </span>
        {sublabel && (
          <span className="mono" style={{ fontSize: 10.5, color: "#64748b", marginTop: 2 }}>
            {sublabel}
          </span>
        )}
      </div>
    </div>
  );
};
