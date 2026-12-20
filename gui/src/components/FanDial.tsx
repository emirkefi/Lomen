import React from "react";
import { useSpringValue } from "../hooks/useSpringValue";

interface FanDialProps {
  label: string;
  rpm: number;
  dutyPct: number;
  accentColor: string;
  reduceMotion?: boolean;
}

export const FanDial: React.FC<FanDialProps> = ({
  label,
  rpm,
  dutyPct,
  accentColor,
  reduceMotion = false,
}) => {
  const animRpm = useSpringValue(rpm, { stiffness: 120, damping: 20, reduceMotion });
  const animDuty = useSpringValue(dutyPct, { stiffness: 120, damping: 20, reduceMotion });

  // Scale turbine rotation speed from 3.5s (idle) down to 0.35s (max RPM)
  const spinDuration =
    animRpm < 100
      ? "0s"
      : `${Math.max(0.32, 3.2 - (Math.min(animRpm, 5800) / 5800) * 2.85).toFixed(2)}s`;

  const size = 96;
  const r = 40;
  const circ = 2 * Math.PI * r;
  const dashOffset = circ * (1 - Math.max(0, Math.min(1, animDuty / 100)));

  return (
    <div
      style={{
        display: "flex",
        alignItems: "center",
        gap: 16,
        padding: "12px 14px",
        borderRadius: 12,
        background: "rgba(10, 13, 20, 0.72)",
        border: "1px solid rgba(255,255,255,0.06)",
      }}
    >
      <div style={{ position: "relative", width: size, height: size, flexShrink: 0 }}>
        <svg width={size} height={size} viewBox={`0 0 ${size} ${size}`}>
          <circle
            cx={size / 2}
            cy={size / 2}
            r={r}
            fill="none"
            stroke="rgba(255,255,255,0.07)"
            strokeWidth={6}
          />
          <circle
            cx={size / 2}
            cy={size / 2}
            r={r}
            fill="none"
            stroke={accentColor}
            strokeWidth={6}
            strokeDasharray={circ}
            strokeDashoffset={dashOffset}
            strokeLinecap="round"
            transform={`rotate(-90 ${size / 2} ${size / 2})`}
            style={{ filter: `drop-shadow(0 0 6px ${accentColor}88)` }}
          />
          {/* Stylized 6-blade turbine impeller */}
          <g
            className={reduceMotion || animRpm < 100 ? undefined : "fan-impeller"}
            style={{ ["--fan-spin-dur" as string]: spinDuration }}
          >
            {[0, 60, 120, 180, 240, 300].map((deg) => (
              <path
                key={deg}
                d="M48 48 C52 38, 60 32, 65 36 C60 44, 54 47, 48 48 Z"
                fill={accentColor}
                fillOpacity={0.78}
                transform={`rotate(${deg} 48 48)`}
              />
            ))}
            <circle cx={48} cy={48} r={6} fill="#0e121a" stroke={accentColor} strokeWidth={2} />
          </g>
        </svg>
      </div>

      <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
        <span
          style={{
            fontSize: 11,
            fontWeight: 600,
            letterSpacing: "0.08em",
            textTransform: "uppercase",
            color: "#94a3b8",
          }}
        >
          {label}
        </span>
        <span className="mono" style={{ fontSize: 24, fontWeight: 700, color: "#f8fafc" }}>
          {Math.round(animRpm)}
          <span style={{ fontSize: 11, color: "#64748b", marginLeft: 4 }}>RPM</span>
        </span>
        <span className="mono" style={{ fontSize: 12, color: accentColor }}>
          PWM {Math.round(animDuty)}%
        </span>
      </div>
    </div>
  );
};
