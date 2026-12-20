import React from "react";
import {
  Activity,
  BatteryCharging,
  Cpu,
  Flame,
  Gauge,
  Leaf,
  Monitor,
  ShieldAlert,
  Zap,
} from "lucide-react";
import type {
  CapabilityManifest,
  PerformanceProfile,
  TelemetryFrame,
} from "../../../shared/ts/ipc";
import { RadialGauge } from "../components/RadialGauge";
import { FanDial } from "../components/FanDial";
import { TempSparkline } from "../components/TempSparkline";
import { useSpringValue } from "../hooks/useSpringValue";

interface OverviewViewProps {
  telemetry: TelemetryFrame | null;
  history: Array<{ cpu: number; gpu: number }>;
  capabilities: CapabilityManifest | null;
  profile: PerformanceProfile;
  reduceMotion: boolean;
  onSelectProfile: (profile: PerformanceProfile) => void;
}

const PROFILES: Array<{
  id: PerformanceProfile;
  label: string;
  desc: string;
  icon: React.ReactNode;
}> = [
  { id: "eco", label: "Eco", desc: "Whisper quiet · Low TDP", icon: <Leaf size={15} /> },
  { id: "balanced", label: "Balanced", desc: "Adaptive thermal target", icon: <Gauge size={15} /> },
  { id: "performance", label: "Performance", desc: "Maximum boost & cooling", icon: <Flame size={15} /> },
];

export const OverviewView: React.FC<OverviewViewProps> = ({
  telemetry,
  history,
  capabilities,
  profile,
  reduceMotion,
  onSelectProfile,
}) => {
  const sysPower = useSpringValue(telemetry?.system_power_w ?? 0, { reduceMotion });
  const activeIdx = Math.max(
    0,
    PROFILES.findIndex((p) => p.id === profile)
  );

  const isWatchdogTripped =
    telemetry && typeof telemetry.watchdog === "object" && "safety_override" in telemetry.watchdog;

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 18 }}>
      {isWatchdogTripped && typeof telemetry.watchdog === "object" && (
        <div className="watchdog-banner">
          <ShieldAlert size={18} />
          <div>
            <strong>Thermal Safety Watchdog Active:</strong>{" "}
            {telemetry.watchdog.safety_override.reason}
          </div>
        </div>
      )}

      {/* Performance Mode Selector */}
      <div className="card">
        <div className="card-header">
          <div className="card-title">
            <Zap size={14} color="#e11d48" /> Performance Profile
          </div>
          <span className="badge">
            {capabilities?.platform_profile === false
              ? "ACPI Platform Profile Unsupported"
              : "hp-wmi · ACPI Platform Profile"}
          </span>
        </div>

        <div className="pill-selector">
          <div
            className={`pill-indicator ${profile}`}
            style={{ transform: `translateX(${activeIdx * 100}%)` }}
          />
          {PROFILES.map((p) => (
            <button
              key={p.id}
              type="button"
              className={`pill-btn ${profile === p.id ? "active" : ""}`}
              disabled={capabilities?.platform_profile === false}
              onClick={() => onSelectProfile(p.id)}
            >
              {p.icon}
              <span>{p.label}</span>
            </button>
          ))}
        </div>
      </div>

      {/* CPU & GPU Telemetry Rings */}
      <div className="grid-2">
        <div className="card">
          <div className="card-header">
            <div className="card-title">
              <Cpu size={14} color="#e11d48" /> Processor Telemetry
            </div>
            <span className="badge mono">
              {telemetry ? `${telemetry.cpu_freq_mhz} MHz` : "-- MHz"}
            </span>
          </div>
          <div style={{ display: "flex", justifyContent: "space-around", alignItems: "center", padding: "6px 0" }}>
            <RadialGauge
              value={telemetry?.cpu_temp_c ?? 0}
              max={100}
              unit="°C"
              label="CPU Temp"
              sublabel={telemetry ? `${telemetry.cpu_power_w.toFixed(1)} W` : "-- W"}
              accentColor={(telemetry?.cpu_temp_c ?? 0) >= 88 ? "#ef4444" : "#e11d48"}
              reduceMotion={reduceMotion}
            />
            <RadialGauge
              value={telemetry?.cpu_load_pct ?? 0}
              max={100}
              unit="%"
              label="CPU Load"
              sublabel="All Cores"
              accentColor="#f43f5e"
              reduceMotion={reduceMotion}
            />
          </div>
        </div>

        <div className="card">
          <div className="card-header">
            <div className="card-title">
              <Monitor size={14} color="#0ea5e9" /> Graphics Telemetry
            </div>
            <span className="badge mono">
              {telemetry ? `${telemetry.gpu_clock_mhz} MHz` : "-- MHz"}
            </span>
          </div>
          <div style={{ display: "flex", justifyContent: "space-around", alignItems: "center", padding: "6px 0" }}>
            <RadialGauge
              value={telemetry?.gpu_temp_c ?? 0}
              max={100}
              unit="°C"
              label="GPU Temp"
              sublabel={telemetry ? `${telemetry.gpu_power_w.toFixed(1)} W` : "-- W"}
              accentColor="#0ea5e9"
              reduceMotion={reduceMotion}
            />
            <RadialGauge
              value={telemetry?.gpu_load_pct ?? 0}
              max={100}
              unit="%"
              label="GPU Load"
              sublabel={
                telemetry
                  ? `${(telemetry.gpu_vram_used_mb / 1024).toFixed(1)} / ${(telemetry.gpu_vram_total_mb / 1024).toFixed(0)} GB`
                  : "-- GB"
              }
              accentColor="#38bdf8"
              reduceMotion={reduceMotion}
            />
          </div>
        </div>
      </div>

      {/* Fans + System Power */}
      <div className="grid-3">
        <div className="card" style={{ gridColumn: "span 2" }}>
          <div className="card-header">
            <div className="card-title">
              <Activity size={14} color="#10b981" /> Active Cooling
            </div>
            <span className="badge ok mono">
              MODE: {(telemetry?.fan_mode ?? "auto").toUpperCase()}
            </span>
          </div>
          <div className="grid-2">
            <FanDial
              label="CPU Fan"
              rpm={telemetry?.fan_cpu_rpm ?? 0}
              dutyPct={telemetry?.fan_cpu_duty_pct ?? 0}
              accentColor="#e11d48"
              reduceMotion={reduceMotion}
            />
            <FanDial
              label="GPU Fan"
              rpm={telemetry?.fan_gpu_rpm ?? 0}
              dutyPct={telemetry?.fan_gpu_duty_pct ?? 0}
              accentColor="#0ea5e9"
              reduceMotion={reduceMotion}
            />
          </div>
        </div>

        <div className="card" style={{ display: "flex", flexDirection: "column", justifyContent: "space-between" }}>
          <div className="card-header">
            <div className="card-title">
              <BatteryCharging size={14} color="#f59e0b" /> System Power
            </div>
            <span className="badge">
              {telemetry?.ac_connected ? "AC Power" : "Battery"}
            </span>
          </div>

          <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
            <span style={{ fontSize: 11, color: "#94a3b8", textTransform: "uppercase", letterSpacing: "0.08em" }}>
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
              {telemetry?.battery_pct ?? 100}%
            </span>
          </div>
        </div>
      </div>

      {/* Live Thermal Sparkline */}
      <div className="card">
        <div className="card-header">
          <div className="card-title">
            <Activity size={14} color="#e11d48" /> Thermal History (Live 60 FPS Stream)
          </div>
          <div style={{ display: "flex", gap: 12, fontSize: 11 }} className="mono">
            <span style={{ color: "#e11d48" }}>● CPU {telemetry?.cpu_temp_c.toFixed(1) ?? "--"}°C</span>
            <span style={{ color: "#0ea5e9" }}>● GPU {telemetry?.gpu_temp_c.toFixed(1) ?? "--"}°C</span>
          </div>
        </div>
        <TempSparkline history={history} />
      </div>
    </div>
  );
};
