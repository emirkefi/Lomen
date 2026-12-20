import React, { useState } from "react";
import { Fan, ShieldCheck, Sliders, Wind } from "lucide-react";
import type {
  CapabilityManifest,
  FanConfig,
  FanCurvePoint,
  FanMode,
  TelemetryFrame,
} from "../../../shared/protocol/ts/protocol";
import { FanCurveEditor } from "../components/FanCurveEditor";

interface FanStudioViewProps {
  fanConfig: FanConfig;
  telemetry: TelemetryFrame | null;
  capabilities: CapabilityManifest | null;
  onSaveFanConfig: (cfg: FanConfig) => Promise<void>;
}

const PRESETS: Record<string, FanCurvePoint[]> = {
  Silent: [
    { temp_c: 42, duty_pct: 15 },
    { temp_c: 58, duty_pct: 30 },
    { temp_c: 72, duty_pct: 52 },
    { temp_c: 84, duty_pct: 78 },
    { temp_c: 91, duty_pct: 100 },
  ],
  Balanced: [
    { temp_c: 40, duty_pct: 25 },
    { temp_c: 55, duty_pct: 40 },
    { temp_c: 70, duty_pct: 65 },
    { temp_c: 82, duty_pct: 85 },
    { temp_c: 90, duty_pct: 100 },
  ],
  Aggressive: [
    { temp_c: 36, duty_pct: 40 },
    { temp_c: 50, duty_pct: 60 },
    { temp_c: 64, duty_pct: 80 },
    { temp_c: 76, duty_pct: 95 },
    { temp_c: 85, duty_pct: 100 },
  ],
};

export const FanStudioView: React.FC<FanStudioViewProps> = ({
  fanConfig,
  telemetry,
  capabilities,
  onSaveFanConfig,
}) => {
  const [draft, setDraft] = useState<FanConfig>(fanConfig);
  const [activeCurve, setActiveCurve] = useState<"cpu" | "gpu">("cpu");
  const [saving, setSaving] = useState(false);

  const canManual = capabilities?.fan_manual_control !== false;
  const canCurve = capabilities?.fan_curve_control !== false;
  const canControl = canManual || canCurve;

  const setMode = async (mode: FanMode) => {
    const next = { ...draft, mode };
    setDraft(next);
    setSaving(true);
    try {
      await onSaveFanConfig(next);
    } finally {
      setSaving(false);
    }
  };

  const applyDraft = async () => {
    setSaving(true);
    try {
      await onSaveFanConfig(draft);
    } finally {
      setSaving(false);
    }
  };

  const currentCurve = activeCurve === "cpu" ? draft.cpu_curve : draft.gpu_curve;

  const updatePoints = (points: FanCurvePoint[]) => {
    if (activeCurve === "cpu") {
      setDraft({ ...draft, mode: "curve", cpu_curve: { ...draft.cpu_curve, points } });
    } else {
      setDraft({ ...draft, mode: "curve", gpu_curve: { ...draft.gpu_curve, points } });
    }
  };

  const updateHysteresis = (hysteresis_c: number) => {
    if (activeCurve === "cpu") {
      setDraft({ ...draft, cpu_curve: { ...draft.cpu_curve, hysteresis_c } });
    } else {
      setDraft({ ...draft, gpu_curve: { ...draft.gpu_curve, hysteresis_c } });
    }
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 18 }}>
      {/* Fan Mode Bar */}
      <div className="card">
        <div className="card-header">
          <div className="card-title">
            <Fan size={14} color="#e11d48" /> Fan Control Mode
          </div>
          <span className="badge ok">
            <ShieldCheck size={12} /> 92°C Safety Watchdog Armed
          </span>
        </div>

        <div style={{ display: "grid", gridTemplateColumns: "repeat(4, 1fr)", gap: 10 }}>
          {(
            [
              { id: "auto", label: "BIOS Auto", desc: "EC managed" },
              { id: "max", label: "Max Cooling", desc: "100% full blast" },
              { id: "manual", label: "Manual PWM", desc: "Fixed duty %" },
              { id: "curve", label: "Custom Curve", desc: "Multi-point + hysteresis" },
            ] as const
          ).map((m) => (
            <button
              key={m.id}
              type="button"
              className={`btn ${draft.mode === m.id ? "btn-primary" : ""}`}
              disabled={!canControl || saving}
              onClick={() => setMode(m.id)}
              style={{ flexDirection: "column", padding: "12px 10px", gap: 3 }}
            >
              <span style={{ fontWeight: 600 }}>{m.label}</span>
              <span style={{ fontSize: 10.5, opacity: 0.78 }}>{m.desc}</span>
            </button>
          ))}
        </div>
      </div>

      {/* Interactive Multi-Point Curve Studio */}
      <div className="card">
        <div className="card-header">
          <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
            <div className="card-title">
              <Wind size={14} color="#0ea5e9" /> Multi-Point Fan Curve Studio
            </div>
            <div style={{ display: "flex", gap: 6 }}>
              <button
                type="button"
                className={`btn ${activeCurve === "cpu" ? "btn-primary" : ""}`}
                onClick={() => setActiveCurve("cpu")}
                style={{ padding: "5px 11px", fontSize: 11.5 }}
              >
                CPU Curve
              </button>
              <button
                type="button"
                className={`btn ${activeCurve === "gpu" ? "btn-primary" : ""}`}
                onClick={() => setActiveCurve("gpu")}
                style={{ padding: "5px 11px", fontSize: 11.5 }}
              >
                GPU Curve
              </button>
            </div>
          </div>

          <div style={{ display: "flex", gap: 6 }}>
            {Object.entries(PRESETS).map(([name, pts]) => (
              <button
                key={name}
                type="button"
                className="btn"
                disabled={!canControl}
                onClick={() => updatePoints(pts)}
                style={{ padding: "5px 10px", fontSize: 11 }}
              >
                {name}
              </button>
            ))}
          </div>
        </div>

        <FanCurveEditor
          points={currentCurve.points}
          currentTempC={
            activeCurve === "cpu"
              ? telemetry?.cpu_temp_c ?? 55
              : telemetry?.gpu_temp_c ?? 50
          }
          currentDutyPct={
            activeCurve === "cpu"
              ? telemetry?.fan_cpu_duty_pct ?? 40
              : telemetry?.fan_gpu_duty_pct ?? 38
          }
          accentColor={activeCurve === "cpu" ? "#e11d48" : "#0ea5e9"}
          disabled={!canControl}
          onChange={updatePoints}
        />

        <div
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            marginTop: 14,
            paddingTop: 14,
            borderTop: "1px solid rgba(255,255,255,0.06)",
            gap: 20,
          }}
        >
          <div style={{ flex: 1, maxWidth: 320 }}>
            <div style={{ display: "flex", justifyContent: "space-between", fontSize: 12, marginBottom: 6 }}>
              <span style={{ color: "#94a3b8" }}>Cool-down Hysteresis</span>
              <span className="mono" style={{ color: "#f8fafc" }}>
                {currentCurve.hysteresis_c} °C
              </span>
            </div>
            <input
              type="range"
              min={1}
              max={10}
              value={currentCurve.hysteresis_c}
              disabled={!canControl}
              onChange={(e) => updateHysteresis(Number(e.target.value))}
            />
          </div>

          <button
            type="button"
            className="btn btn-primary"
            disabled={!canControl || saving}
            onClick={applyDraft}
          >
            {saving ? "Applying..." : "Apply Fan Curve"}
          </button>
        </div>
      </div>

      {/* Manual Duty Sliders */}
      <div className="card">
        <div className="card-header">
          <div className="card-title">
            <Sliders size={14} color="#f59e0b" /> Manual PWM Override
          </div>
          <span className="badge mono">
            CPU {draft.manual_cpu_pct}% · GPU {draft.manual_gpu_pct}%
          </span>
        </div>

        <div className="grid-2">
          <div>
            <div style={{ display: "flex", justifyContent: "space-between", fontSize: 12, marginBottom: 8 }}>
              <span style={{ color: "#94a3b8" }}>CPU Fan Target Duty</span>
              <span className="mono">{draft.manual_cpu_pct}%</span>
            </div>
            <input
              type="range"
              min={15}
              max={100}
              value={draft.manual_cpu_pct}
              disabled={!canControl}
              onChange={(e) =>
                setDraft({ ...draft, mode: "manual", manual_cpu_pct: Number(e.target.value) })
              }
            />
          </div>
          <div>
            <div style={{ display: "flex", justifyContent: "space-between", fontSize: 12, marginBottom: 8 }}>
              <span style={{ color: "#94a3b8" }}>GPU Fan Target Duty</span>
              <span className="mono">{draft.manual_gpu_pct}%</span>
            </div>
            <input
              type="range"
              min={15}
              max={100}
              value={draft.manual_gpu_pct}
              disabled={!canControl}
              onChange={(e) =>
                setDraft({ ...draft, mode: "manual", manual_gpu_pct: Number(e.target.value) })
              }
            />
          </div>
        </div>
      </div>
    </div>
  );
};
