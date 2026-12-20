import React, { useState } from "react";
import { BatteryCharging, Cpu, Monitor, RefreshCw } from "lucide-react";
import type {
  CapabilityManifest,
  GpuMuxMode,
  GpuStatus,
  PowerConfig,
} from "../../../shared/protocol/ts/protocol";

interface PowerGpuViewProps {
  power: PowerConfig;
  gpu: GpuStatus;
  capabilities: CapabilityManifest | null;
  onSetTdp: (pl1: number, pl2: number) => Promise<void>;
  onSetBatteryLimit: (enabled: boolean, pct: number) => Promise<void>;
  onSetGpuMux: (mode: GpuMuxMode) => Promise<void>;
}

const MUX_META: Record<GpuMuxMode, { label: string; desc: string }> = {
  hybrid: { label: "Hybrid", desc: "Dynamic iGPU + dGPU offload" },
  dedicated: { label: "Dedicated MUX", desc: "Direct dGPU output, max FPS" },
  integrated: { label: "Integrated Only", desc: "Power down dGPU for battery" },
};

export const PowerGpuView: React.FC<PowerGpuViewProps> = ({
  power,
  gpu,
  capabilities,
  onSetTdp,
  onSetBatteryLimit,
  onSetGpuMux,
}) => {
  const minWatts = capabilities?.cpu_tdp_min_w ?? power.min_watts;
  const maxWatts = capabilities?.cpu_tdp_max_w ?? power.max_watts;
  const [pl1, setPl1] = useState(power.cpu_pl1_watts);
  const [pl2, setPl2] = useState(power.cpu_pl2_watts);
  const [batEnabled, setBatEnabled] = useState(power.battery_charge_limit_enabled);
  const [batPct, setBatPct] = useState(power.battery_charge_limit_pct);
  const [busy, setBusy] = useState(false);

  const canTdp = capabilities?.cpu_tdp_control !== false;
  const muxModes: GpuMuxMode[] = capabilities?.gpu_mux_modes ?? gpu.supported_modes;
  const canMux = muxModes.length > 0;
  const canBat = capabilities?.battery_charge_limit !== false;

  const applyTdp = async () => {
    setBusy(true);
    try {
      await onSetTdp(pl1, Math.max(pl1, pl2));
    } finally {
      setBusy(false);
    }
  };

  const applyBattery = async (nextEnabled: boolean, nextPct: number) => {
    setBatEnabled(nextEnabled);
    setBatPct(nextPct);
    await onSetBatteryLimit(nextEnabled, nextPct);
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 18 }}>
      {/* CPU Power Limits */}
      {canTdp && (
        <div className="card">
          <div className="card-header">
            <div className="card-title">
              <Cpu size={14} color="#e11d48" /> CPU Power Limits (TDP)
            </div>
            <span className="badge mono">BACKEND: {power.backend.toUpperCase()}</span>
          </div>

          <div className="grid-2" style={{ marginBottom: 16 }}>
            <div>
              <div
                style={{
                  display: "flex",
                  justifyContent: "space-between",
                  fontSize: 12.5,
                  marginBottom: 8,
                }}
              >
                <span style={{ color: "#94a3b8" }}>Sustained Limit (PL1 / STAPM)</span>
                <span className="mono" style={{ color: "#f8fafc", fontWeight: 600 }}>
                  {pl1} W
                </span>
              </div>
              <input
                type="range"
                min={minWatts}
                max={maxWatts}
                value={pl1}
                onChange={(e) => {
                  const v = Number(e.target.value);
                  setPl1(v);
                  if (pl2 < v) setPl2(v);
                }}
              />
            </div>

            <div>
              <div
                style={{
                  display: "flex",
                  justifyContent: "space-between",
                  fontSize: 12.5,
                  marginBottom: 8,
                }}
              >
                <span style={{ color: "#94a3b8" }}>Short Boost Limit (PL2 / Fast)</span>
                <span className="mono" style={{ color: "#f8fafc", fontWeight: 600 }}>
                  {pl2} W
                </span>
              </div>
              <input
                type="range"
                min={pl1}
                max={maxWatts}
                value={pl2}
                onChange={(e) => setPl2(Number(e.target.value))}
              />
            </div>
          </div>

          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
            <span style={{ fontSize: 12, color: "#64748b" }}>
              Range: {minWatts}W – {maxWatts}W · Enforced via daemon
            </span>
            <button
              type="button"
              className="btn btn-primary"
              disabled={busy}
              onClick={applyTdp}
            >
              Apply TDP Limits
            </button>
          </div>
        </div>
      )}

      {/* GPU MUX Switcher */}
      {canMux && (
        <div className="card">
          <div className="card-header">
            <div className="card-title">
              <Monitor size={14} color="#0ea5e9" /> Graphics Mode & MUX Switch
            </div>
            <span className="badge mono">MUX: {gpu.mux_backend.toUpperCase()}</span>
          </div>

          <div style={{ marginBottom: 16 }}>
            <div style={{ fontSize: 15, fontWeight: 600, color: "#f8fafc" }}>{gpu.name}</div>
            <div className="mono" style={{ fontSize: 12, color: "#64748b", marginTop: 3 }}>
              Driver {gpu.driver} · Active: {gpu.current_mode.toUpperCase()}
            </div>
          </div>

          <div
            style={{
              display: "grid",
              gridTemplateColumns: `repeat(${muxModes.length}, 1fr)`,
              gap: 10,
            }}
          >
            {muxModes.map((id) => {
              const m = MUX_META[id];
              const isActive = (gpu.pending_mode ?? gpu.current_mode) === id;
              return (
                <button
                  key={id}
                  type="button"
                  className={`btn ${isActive ? "btn-primary" : ""}`}
                  onClick={() => onSetGpuMux(id)}
                  style={{ flexDirection: "column", padding: "14px 12px", gap: 4 }}
                >
                  <span style={{ fontWeight: 600 }}>{m.label}</span>
                  <span style={{ fontSize: 11, opacity: 0.78 }}>{m.desc}</span>
                </button>
              );
            })}
          </div>

          {gpu.reboot_required && (
            <div
              style={{
                marginTop: 14,
                display: "flex",
                alignItems: "center",
                gap: 8,
                fontSize: 12.5,
                color: "#fbbf24",
              }}
            >
              <RefreshCw size={14} />
              <span>
                Pending switch to <strong>{gpu.pending_mode?.toUpperCase()}</strong> — reboot required to apply.
              </span>
            </div>
          )}
        </div>
      )}

      {/* Battery Conservation */}
      {canBat && (
        <div className="card">
          <div className="card-header">
            <div className="card-title">
              <BatteryCharging size={14} color="#10b981" /> Battery Charge Limiter
            </div>
            <span className="badge ok">Supported</span>
          </div>

          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 20 }}>
            <div>
              <div style={{ fontSize: 13.5, fontWeight: 500 }}>
                Cap maximum battery charge to extend Li-Ion longevity
              </div>
              <div style={{ fontSize: 12, color: "#64748b", marginTop: 3 }}>
                Enforces hardware charge threshold when plugged into AC power.
              </div>
            </div>

            <button
              type="button"
              className={`btn ${batEnabled ? "btn-primary" : ""}`}
              onClick={() => applyBattery(!batEnabled, batPct)}
            >
              {batEnabled ? `Capped at ${batPct}%` : "Disabled (100%)"}
            </button>
          </div>

          {batEnabled && (
            <div style={{ marginTop: 14 }}>
              <div style={{ display: "flex", justifyContent: "space-between", fontSize: 12, marginBottom: 6 }}>
                <span style={{ color: "#94a3b8" }}>Charge Cap Threshold</span>
                <span className="mono">{batPct}%</span>
              </div>
              <input
                type="range"
                min={60}
                max={95}
                step={5}
                value={batPct}
                onChange={(e) => applyBattery(true, Number(e.target.value))}
              />
            </div>
          )}
        </div>
      )}
    </div>
  );
};
