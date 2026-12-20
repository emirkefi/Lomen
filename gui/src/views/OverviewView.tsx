import React, { useState } from "react";
import {
  Activity,
  AlertTriangle,
  BatteryCharging,
  Cpu,
  Flame,
  Gauge,
  History,
  Leaf,
  Monitor,
  ShieldAlert,
  Zap,
} from "lucide-react";
import type {
  BottleneckFlag,
  CapabilityManifest,
  PerformanceProfile,
  TelemetryFrame,
} from "../../../shared/protocol/ts/protocol";
import { RadialGauge } from "../components/RadialGauge";
import { FanDial } from "../components/FanDial";
import { TempSparkline } from "../components/TempSparkline";
import { useSpringValue } from "../hooks/useSpringValue";

interface OverviewViewProps {
  telemetry: TelemetryFrame | null;
  history: TelemetryFrame[];
  capabilities: CapabilityManifest | null;
  profile: PerformanceProfile;
  reduceMotion: boolean;
  onSelectProfile: (profile: PerformanceProfile) => void;
  onLoadHistory: () => Promise<void>;
}

const PROFILE_META: Record<
  PerformanceProfile,
  { label: string; desc: string; icon: React.ReactNode }
> = {
  eco: { label: "Eco", desc: "Whisper quiet · Low TDP", icon: <Leaf size={15} /> },
  balanced: { label: "Balanced", desc: "Adaptive thermal target", icon: <Gauge size={15} /> },
  performance: { label: "Performance", desc: "Maximum boost & cooling", icon: <Flame size={15} /> },
};

const BOTTLENECK_META: Record<BottleneckFlag, { label: string; tone: "danger" | "warn" }> = {
  THERMAL_THROTTLE: { label: "Thermal Throttle", tone: "danger" },
  POWER_LIMIT: { label: "Power Limit", tone: "warn" },
  VRAM_LIMIT: { label: "VRAM Limit", tone: "warn" },
  FAN_STALL: { label: "Fan Stall", tone: "danger" },
};

export const OverviewView: React.FC<OverviewViewProps> = ({
  telemetry,
  history,
  capabilities,
  profile,
  reduceMotion,
  onSelectProfile,
  onLoadHistory,
}) => {
  const [replayIndex, setReplayIndex] = useState<number | null>(null);
  const activeFrame =
    replayIndex !== null && history[replayIndex] ? history[replayIndex] : telemetry;

  const sysPower = useSpringValue(activeFrame?.system_power_w ?? 0, { reduceMotion });

  const supportedProfiles: PerformanceProfile[] =
    capabilities && capabilities.supported_profiles.length > 0
      ? capabilities.supported_profiles
      : ["eco", "balanced", "performance"];
  const activeIdx = Math.max(
    0,
    supportedProfiles.findIndex((p) => p === profile)
  );

  const isWatchdogTripped =
    activeFrame &&
    typeof activeFrame.watchdog === "object" &&
    "safety_override" in activeFrame.watchdog;

  const bottlenecks = activeFrame?.bottlenecks ?? [];
  const sparklineData = history.map((f) => ({ cpu: f.cpu_temp_c, gpu: f.gpu_temp_c }));

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 18 }}>
      {isWatchdogTripped && typeof activeFrame.watchdog === "object" && (
        <div className="watchdog-banner">
          <ShieldAlert size={18} />
          <div>
            <strong>Thermal Safety Watchdog Active:</strong>{" "}
            {activeFrame.watchdog.safety_override.reason}
          </div>
        </div>
      )}

      {/* Bottleneck Badges */}
      {bottlenecks.length > 0 && (
        <div className="card" style={{ padding: "12px 16px" }}>
          <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
            <span
              style={{
                display: "inline-flex",
                alignItems: "center",
                gap: 6,
                fontSize: 12,
                color: "#94a3b8",
                fontWeight: 600,
              }}
            >
              <AlertTriangle size={14} color="#f59e0b" /> Active Bottlenecks:
            </span>
            {bottlenecks.map((flag) => {
              const meta = BOTTLENECK_META[flag];
              return (
                <span key={flag} className={`badge ${meta.tone} mono`}>
                  {meta.label}
                </span>
              );
            })}
          </div>
        </div>
      )}

      {/* Performance Mode Selector */}
      {supportedProfiles.length > 0 && (
        <div className="card">
          <div className="card-header">
            <div className="card-title">
              <Zap size={14} color="#e11d48" /> Performance Profile
            </div>
            <span className="badge mono">
              {capabilities?.active_adapters.length
                ? capabilities.active_adapters.join(" · ")
                : "ACPI Platform Profile"}
            </span>
          </div>

          <div
            className="pill-selector"
            style={{ gridTemplateColumns: `repeat(${supportedProfiles.length}, 1fr)` }}
          >
            <div
              className={`pill-indicator ${profile}`}
              style={{
                width: `calc((100% - 8px) / ${supportedProfiles.length})`,
                transform: `translateX(${activeIdx * 100}%)`,
              }}
            />
            {supportedProfiles.map((id) => {
              const p = PROFILE_META[id];
              return (
                <button
                  key={id}
                  type="button"
                  className={`pill-btn ${profile === id ? "active" : ""}`}
                  onClick={() => onSelectProfile(id)}
                >
                  {p.icon}
                  <span>{p.label}</span>
                </button>
              );
            })}
          </div>
        </div>
      )}

      {/* CPU & GPU Telemetry Rings */}
      <div className={capabilities?.gpu_telemetry === false ? "grid-1" : "grid-2"}>
        <div className="card">
          <div className="card-header">
            <div className="card-title">
              <Cpu size={14} color="#e11d48" /> Processor Telemetry
            </div>
            <span className="badge mono">
              {activeFrame ? `${activeFrame.cpu_freq_mhz} MHz` : "-- MHz"}
            </span>
          </div>
          <div
            style={{
              display: "flex",
              justifyContent: "space-around",
              alignItems: "center",
              padding: "6px 0",
            }}
          >
            <RadialGauge
              value={activeFrame?.cpu_temp_c ?? 0}
              max={100}
              unit="°C"
              label="CPU Temp"
              sublabel={activeFrame ? `${activeFrame.cpu_power_w.toFixed(1)} W` : "-- W"}
              accentColor={(activeFrame?.cpu_temp_c ?? 0) >= 88 ? "#ef4444" : "#e11d48"}
              reduceMotion={reduceMotion}
            />
            <RadialGauge
              value={activeFrame?.cpu_load_pct ?? 0}
              max={100}
              unit="%"
              label="CPU Load"
              sublabel="All Cores"
              accentColor="#f43f5e"
              reduceMotion={reduceMotion}
            />
          </div>
        </div>

        {capabilities?.gpu_telemetry !== false && (
          <div className="card">
            <div className="card-header">
              <div className="card-title">
                <Monitor size={14} color="#0ea5e9" /> Graphics Telemetry
              </div>
              <span className="badge mono">
                {activeFrame ? `${activeFrame.gpu_clock_mhz} MHz` : "-- MHz"}
              </span>
            </div>
            <div
              style={{
                display: "flex",
                justifyContent: "space-around",
                alignItems: "center",
                padding: "6px 0",
              }}
            >
              <RadialGauge
                value={activeFrame?.gpu_temp_c ?? 0}
                max={100}
                unit="°C"
                label="GPU Temp"
                sublabel={activeFrame ? `${activeFrame.gpu_power_w.toFixed(1)} W` : "-- W"}
                accentColor="#0ea5e9"
                reduceMotion={reduceMotion}
              />
              <RadialGauge
                value={activeFrame?.gpu_load_pct ?? 0}
                max={100}
                unit="%"
                label="GPU Load"
                sublabel={
                  activeFrame
                    ? `${(activeFrame.gpu_vram_used_mb / 1024).toFixed(1)} / ${(activeFrame.gpu_vram_total_mb / 1024).toFixed(0)} GB`
                    : "-- GB"
                }
                accentColor="#38bdf8"
                reduceMotion={reduceMotion}
              />
            </div>
          </div>
        )}
      </div>

      {/* Fans + System Power */}
      <div className="grid-3">
        {capabilities?.fan_rpm_read !== false && (
          <div className="card" style={{ gridColumn: "span 2" }}>
            <div className="card-header">
              <div className="card-title">
                <Activity size={14} color="#10b981" /> Active Cooling
              </div>
              <span className="badge ok mono">
                MODE: {(activeFrame?.fan_mode ?? "auto").toUpperCase()}
              </span>
            </div>
            <div className="grid-2">
              <FanDial
                label="CPU Fan"
                rpm={activeFrame?.fan_cpu_rpm ?? 0}
                dutyPct={activeFrame?.fan_cpu_duty_pct ?? 0}
                accentColor="#e11d48"
                reduceMotion={reduceMotion}
              />
              <FanDial
                label="GPU Fan"
                rpm={activeFrame?.fan_gpu_rpm ?? 0}
                dutyPct={activeFrame?.fan_gpu_duty_pct ?? 0}
                accentColor="#0ea5e9"
                reduceMotion={reduceMotion}
              />
            </div>
          </div>
        )}

        <div
          className="card"
          style={{
            display: "flex",
            flexDirection: "column",
            justifyContent: "space-between",
            gridColumn: capabilities?.fan_rpm_read === false ? "span 3" : undefined,
          }}
        >
          <div className="card-header">
            <div className="card-title">
              <BatteryCharging size={14} color="#f59e0b" /> System Power
            </div>
            <span className="badge">
              {activeFrame?.ac_connected ? "AC Power" : "Battery"}
            </span>
          </div>

          <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
            <span
              style={{
                fontSize: 11,
                color: "#94a3b8",
                textTransform: "uppercase",
                letterSpacing: "0.08em",
              }}
            >
              Total Package Draw
            </span>
            <span className="mono" style={{ fontSize: 34, fontWeight: 700, color: "#f8fafc" }}>
              {sysPower.toFixed(1)}
              <span style={{ fontSize: 14, color: "#f59e0b", marginLeft: 4 }}>W</span>
            </span>
          </div>

          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              paddingTop: 12,
              borderTop: "1px solid rgba(255,255,255,0.06)",
              fontSize: 12,
              color: "#94a3b8",
            }}
          >
            <span>Battery Charge</span>
            <span className="mono" style={{ color: "#10b981", fontWeight: 600 }}>
              {activeFrame?.battery_pct ?? 100}%
            </span>
          </div>
        </div>
      </div>

      {/* 5-Minute Thermal History & Replay */}
      <div className="card">
        <div className="card-header">
          <div className="card-title">
            <History size={14} color="#e11d48" /> Thermal History (5-Min Replay · {history.length} frames)
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
            <div style={{ display: "flex", gap: 12, fontSize: 11 }} className="mono">
              <span style={{ color: "#e11d48" }}>
                ● CPU {activeFrame?.cpu_temp_c.toFixed(1) ?? "--"}°C
              </span>
              <span style={{ color: "#0ea5e9" }}>
                ● GPU {activeFrame?.gpu_temp_c.toFixed(1) ?? "--"}°C
              </span>
            </div>
            <button
              type="button"
              className="btn"
              style={{ padding: "4px 9px", fontSize: 11 }}
              onClick={() => {
                setReplayIndex(null);
                void onLoadHistory();
              }}
            >
              {replayIndex !== null ? "Live" : "Sync 5m"}
            </button>
          </div>
        </div>
        <TempSparkline history={sparklineData} />
        {history.length > 1 && (
          <div style={{ marginTop: 10 }}>
            <div
              style={{
                display: "flex",
                justifyContent: "space-between",
                fontSize: 11,
                color: "#94a3b8",
                marginBottom: 4,
              }}
            >
              <span>
                {replayIndex !== null
                  ? `Replaying frame ${replayIndex + 1} / ${history.length} (${activeFrame?.timestamp.slice(11, 19) ?? ""})`
                  : "Live stream (drag slider to scrub 5-minute history)"}
              </span>
              {replayIndex !== null && (
                <button
                  type="button"
                  className="btn"
                  style={{ padding: "2px 8px", fontSize: 10.5 }}
                  onClick={() => setReplayIndex(null)}
                >
                  Resume Live
                </button>
              )}
            </div>
            <input
              type="range"
              min={0}
              max={history.length - 1}
              value={replayIndex ?? history.length - 1}
              onChange={(e) => {
                const idx = Number(e.target.value);
                setReplayIndex(idx >= history.length - 1 ? null : idx);
              }}
            />
          </div>
        )}
      </div>
    </div>
  );
};
