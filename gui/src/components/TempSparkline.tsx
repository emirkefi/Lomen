import React from "react";

interface TempPoint {
  cpu: number;
  gpu: number;
}

interface TempSparklineProps {
  history: TempPoint[];
}

export const TempSparkline: React.FC<TempSparklineProps> = ({ history }) => {
  const width = 560;
  const height = 140;
  const padX = 28;
  const padY = 14;
  const minT = 30;
  const maxT = 100;

  const toX = (idx: number, total: number) =>
    padX + (idx / Math.max(1, total - 1)) * (width - padX * 2);
  const toY = (temp: number) => {
    const clamped = Math.max(minT, Math.min(maxT, temp));
    return height - padY - ((clamped - minT) / (maxT - minT)) * (height - padY * 2);
  };

  const pts = history.length >= 2 ? history : [{ cpu: 50, gpu: 45 }, { cpu: 50, gpu: 45 }];

  const cpuLine = pts.map((p, i) => `${i === 0 ? "M" : "L"}${toX(i, pts.length).toFixed(1)},${toY(p.cpu).toFixed(1)}`).join(" ");
  const gpuLine = pts.map((p, i) => `${i === 0 ? "M" : "L"}${toX(i, pts.length).toFixed(1)},${toY(p.gpu).toFixed(1)}`).join(" ");
  const cpuArea = `${cpuLine} L${toX(pts.length - 1, pts.length).toFixed(1)},${height - padY} L${padX},${height - padY} Z`;

  return (
    <svg
      viewBox={`0 0 ${width} ${height}`}
      style={{ width: "100%", height: 145, display: "block" }}
    >
      <defs>
        <linearGradient id="cpuAreaGrad" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="#e11d48" stopOpacity="0.28" />
          <stop offset="100%" stopColor="#e11d48" stopOpacity="0.0" />
        </linearGradient>
      </defs>

      {[40, 60, 80, 92].map((t) => {
        const y = toY(t);
        const isWarn = t === 92;
        return (
          <g key={t}>
            <line
              x1={padX}
              x2={width - padX}
              y1={y}
              y2={y}
              stroke={isWarn ? "rgba(225,29,72,0.35)" : "rgba(255,255,255,0.06)"}
              strokeDasharray={isWarn ? "4 4" : undefined}
            />
            <text
              x={4}
              y={y + 3}
              fill={isWarn ? "#fb7185" : "#64748b"}
              fontSize="9.5"
              fontFamily="JetBrains Mono, monospace"
            >
              {t}°
            </text>
          </g>
        );
      })}

      <path d={cpuArea} fill="url(#cpuAreaGrad)" />
      <path d={gpuLine} fill="none" stroke="#0ea5e9" strokeWidth="2" strokeLinejoin="round" />
      <path d={cpuLine} fill="none" stroke="#e11d48" strokeWidth="2.2" strokeLinejoin="round" />
    </svg>
  );
};
