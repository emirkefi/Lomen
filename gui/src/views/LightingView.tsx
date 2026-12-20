import React, { useState } from "react";
import { Keyboard, Sparkles, Terminal } from "lucide-react";
import type {
  CapabilityManifest,
  LightingConfig,
  OmenKeyAction,
  RgbColor,
  RgbEffect,
} from "../../../shared/ts/ipc";

interface LightingViewProps {
  lighting: LightingConfig;
  omenKeyAction: OmenKeyAction;
  capabilities: CapabilityManifest | null;
  onSaveLighting: (cfg: LightingConfig) => Promise<void>;
  onSaveOmenKey: (action: OmenKeyAction) => Promise<void>;
}

const ZONE_LABELS = ["Zone 1 · Left", "Zone 2 · Center", "Zone 3 · Right", "Zone 4 · WASD"];

const SWATCHES: RgbColor[] = [
  { r: 225, g: 29, b: 72 },
  { r: 244, g: 63, b: 94 },
  { r: 14, g: 165, b: 233 },
  { r: 16, g: 185, b: 129 },
  { r: 245, g: 158, b: 11 },
  { r: 139, g: 92, b: 246 },
  { r: 255, g: 255, b: 255 },
];

const toHex = (c: RgbColor) =>
  "#" + [c.r, c.g, c.b].map((v) => v.toString(16).padStart(2, "0")).join("");

const fromHex = (hex: string): RgbColor => {
  const clean = hex.replace("#", "");
  return {
    r: parseInt(clean.slice(0, 2), 16) || 0,
    g: parseInt(clean.slice(2, 4), 16) || 0,
    b: parseInt(clean.slice(4, 6), 16) || 0,
  };
};

export const LightingView: React.FC<LightingViewProps> = ({
  lighting,
  omenKeyAction,
  capabilities,
  onSaveLighting,
  onSaveOmenKey,
}) => {
  const [draft, setDraft] = useState<LightingConfig>(lighting);
  const [selectedZone, setSelectedZone] = useState<number>(0);

  const canRgb = capabilities?.keyboard_rgb !== false;

  const commit = async (next: LightingConfig) => {
    setDraft(next);
    await onSaveLighting(next);
  };

  const setZoneColor = (color: RgbColor) => {
    const nextZones: [RgbColor, RgbColor, RgbColor, RgbColor] = [...draft.zones] as [
      RgbColor,
      RgbColor,
      RgbColor,
      RgbColor,
    ];
    nextZones[selectedZone] = color;
    void commit({ ...draft, enabled: true, zones: nextZones });
  };

  const zoneCss = (idx: number) => {
    if (!draft.enabled || draft.effect === "off") return "rgba(255,255,255,0.08)";
    const c = draft.zones[idx];
    const alpha = Math.max(0.15, draft.brightness_pct / 100);
    return `rgba(${c.r}, ${c.g}, ${c.b}, ${alpha})`;
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 18 }}>
      {/* Interactive 4-Zone Keyboard Preview */}
      <div className="card">
        <div className="card-header">
          <div className="card-title">
            <Keyboard size={14} color="#e11d48" /> 4-Zone Keyboard RGB Matrix
          </div>
          <span className={`badge ${canRgb ? "ok" : "warn"}`}>
            {canRgb ? `${capabilities?.keyboard_rgb_zones ?? 4} Zones Detected` : "RGB Not Detected"}
          </span>
        </div>

        {/* Stylized OMEN Keyboard Deck */}
        <div
          className={draft.effect === "breathing" && draft.enabled ? "rgb-breathing" : undefined}
          style={{
            display: "grid",
            gridTemplateColumns: "1.1fr 1.2fr 1.1fr 0.9fr",
            gap: 10,
            padding: 16,
            borderRadius: 14,
            background: "#090c12",
            border: "1px solid rgba(255,255,255,0.07)",
            marginBottom: 16,
            ["--rgb-speed" as string]: `${Math.max(1.2, 4.5 - (draft.speed_pct / 100) * 3.0).toFixed(1)}s`,
          }}
        >
          {ZONE_LABELS.map((label, idx) => {
            const c = zoneCss(idx);
            const isSel = selectedZone === idx;
            return (
              <button
                key={label}
                type="button"
                onClick={() => setSelectedZone(idx)}
                style={{
                  position: "relative",
                  height: 82,
                  borderRadius: 10,
                  border: isSel ? "1.5px solid #ffffff" : "1px solid rgba(255,255,255,0.08)",
                  background: `radial-gradient(circle at 50% 60%, ${c}, rgba(14,18,26,0.95) 82%)`,
                  boxShadow: draft.enabled && draft.effect !== "off" ? `0 0 24px ${c}` : "none",
                  cursor: "pointer",
                  display: "flex",
                  flexDirection: "column",
                  alignItems: "center",
                  justifyContent: "center",
                  gap: 6,
                  color: "#f8fafc",
                }}
              >
                <span style={{ fontSize: 12, fontWeight: 600 }}>{label}</span>
                <span className="mono" style={{ fontSize: 10.5, opacity: 0.78 }}>
                  {toHex(draft.zones[idx]).toUpperCase()}
                </span>
              </button>
            );
          })}
        </div>

        {/* Color Picker & Effects */}
        <div className="grid-2">
          <div>
            <div style={{ fontSize: 12, color: "#94a3b8", marginBottom: 8 }}>
              Active Zone Color ({ZONE_LABELS[selectedZone]})
            </div>
            <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
              {SWATCHES.map((s, i) => (
                <button
                  key={i}
                  type="button"
                  disabled={!canRgb}
                  onClick={() => setZoneColor(s)}
                  style={{
                    width: 28,
                    height: 28,
                    borderRadius: 8,
                    border: "1px solid rgba(255,255,255,0.22)",
                    background: toHex(s),
                    cursor: "pointer",
                  }}
                />
              ))}
              <input
                type="color"
                disabled={!canRgb}
                value={toHex(draft.zones[selectedZone])}
                onChange={(e) => setZoneColor(fromHex(e.target.value))}
                style={{
                  width: 34,
                  height: 28,
                  border: "none",
                  background: "transparent",
                  cursor: "pointer",
                }}
              />
            </div>
          </div>

          <div>
            <div style={{ fontSize: 12, color: "#94a3b8", marginBottom: 8 }}>Lighting Effect</div>
            <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
              {(["static", "breathing", "wave", "off"] as RgbEffect[]).map((eff) => (
                <button
                  key={eff}
                  type="button"
                  className={`btn ${draft.effect === eff ? "btn-primary" : ""}`}
                  disabled={!canRgb}
                  onClick={() =>
                    void commit({
                      ...draft,
                      enabled: eff !== "off",
                      effect: eff,
                    })
                  }
                >
                  <Sparkles size={12} />
                  {eff.charAt(0).toUpperCase() + eff.slice(1)}
                </button>
              ))}
            </div>
          </div>
        </div>

        <div className="grid-2" style={{ marginTop: 16 }}>
          <div>
            <div style={{ display: "flex", justifyContent: "space-between", fontSize: 12, marginBottom: 6 }}>
              <span style={{ color: "#94a3b8" }}>Brightness</span>
              <span className="mono">{draft.brightness_pct}%</span>
            </div>
            <input
              type="range"
              min={0}
              max={100}
              value={draft.brightness_pct}
              disabled={!canRgb}
              onChange={(e) =>
                void commit({ ...draft, brightness_pct: Number(e.target.value) })
              }
            />
          </div>
          <div>
            <div style={{ display: "flex", justifyContent: "space-between", fontSize: 12, marginBottom: 6 }}>
              <span style={{ color: "#94a3b8" }}>Animation Speed</span>
              <span className="mono">{draft.speed_pct}%</span>
            </div>
            <input
              type="range"
              min={10}
              max={100}
              value={draft.speed_pct}
              disabled={!canRgb}
              onChange={(e) => void commit({ ...draft, speed_pct: Number(e.target.value) })}
            />
          </div>
        </div>
      </div>

      {/* OMEN Dedicated Hardware Key */}
      <div className="card">
        <div className="card-header">
          <div className="card-title">
            <Terminal size={14} color="#8b5cf6" /> OMEN Hardware Key Action
          </div>
          <span className="badge">evdev / hpqBEvnt</span>
        </div>

        <div style={{ display: "grid", gridTemplateColumns: "repeat(4, 1fr)", gap: 10 }}>
          {(
            [
              { id: "toggle_window", label: "Summon OmenDeck" },
              { id: "cycle_profile", label: "Cycle Profile" },
              { id: "toggle_max_fan", label: "Toggle Max Fan" },
              { id: "disabled", label: "Disabled" },
            ] as const
          ).map((item) => (
            <button
              key={item.id}
              type="button"
              className={`btn ${omenKeyAction === item.id ? "btn-primary" : ""}`}
              onClick={() => void onSaveOmenKey(item.id)}
              style={{ padding: "12px 10px" }}
            >
              {item.label}
            </button>
          ))}
        </div>
      </div>
    </div>
  );
};
