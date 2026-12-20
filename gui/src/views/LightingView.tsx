import React, { useState } from "react";
import { Gamepad2, Keyboard, Plus, Sparkles } from "lucide-react";
import type {
  CapabilityManifest,
  GameProfileRule,
  LightingConfig,
  PerformanceProfile,
  RgbColor,
  RgbEffect,
} from "../../../shared/protocol/ts/protocol";

interface LightingViewProps {
  lighting: LightingConfig;
  capabilities: CapabilityManifest | null;
  onSaveLighting: (cfg: LightingConfig) => Promise<void>;
  onRegisterGame: (rule: GameProfileRule) => Promise<void>;
}

const SWATCHES: RgbColor[] = [
  { r: 225, g: 29, b: 72 },
  { r: 244, g: 63, b: 94 },
  { r: 14, g: 165, b: 233 },
  { r: 16, g: 185, b: 129 },
  { r: 245, g: 158, b: 11 },
  { r: 139, g: 92, b: 246 },
  { r: 255, g: 255, b: 255 },
];

const DEFAULT_COLOR: RgbColor = { r: 225, g: 29, b: 72 };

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
  capabilities,
  onSaveLighting,
  onRegisterGame,
}) => {
  const [draft, setDraft] = useState<LightingConfig>(lighting);
  const [selectedZone, setSelectedZone] = useState<number>(0);
  const [gameExe, setGameExe] = useState<string>("");
  const [gameProfile, setGameProfile] = useState<PerformanceProfile>("performance");
  const [savingGame, setSavingGame] = useState<boolean>(false);

  const zoneCount = capabilities?.rgb_zones ?? draft.zones.length;
  const canRgb = zoneCount > 0;
  const effects: RgbEffect[] =
    capabilities && capabilities.rgb_effects.length > 0
      ? capabilities.rgb_effects
      : ["static", "breathing", "wave", "off"];
  const canGameProfiles = capabilities?.game_profiles !== false;
  const supportedProfiles: PerformanceProfile[] =
    capabilities && capabilities.supported_profiles.length > 0
      ? capabilities.supported_profiles
      : ["eco", "balanced", "performance"];

  const normalizedZones: RgbColor[] = Array.from({ length: zoneCount }, (_, i) =>
    draft.zones[i] ?? DEFAULT_COLOR
  );
  const safeSelected = Math.min(selectedZone, Math.max(0, zoneCount - 1));

  const commit = async (next: LightingConfig) => {
    setDraft(next);
    await onSaveLighting(next);
  };

  const setZoneColor = (color: RgbColor) => {
    const nextZones = [...normalizedZones];
    nextZones[safeSelected] = color;
    void commit({ ...draft, enabled: true, zones: nextZones });
  };

  const zoneCss = (idx: number) => {
    if (!draft.enabled || draft.effect === "off") return "rgba(255,255,255,0.08)";
    const c = normalizedZones[idx] ?? DEFAULT_COLOR;
    const alpha = Math.max(0.15, draft.brightness_pct / 100);
    return `rgba(${c.r}, ${c.g}, ${c.b}, ${alpha})`;
  };

  const handleAddGame = async () => {
    const exe = gameExe.trim();
    if (!exe) return;
    setSavingGame(true);
    try {
      await onRegisterGame({
        id: exe.toLowerCase().replace(/[^a-z0-9_-]/g, "_"),
        executable: exe,
        profile: gameProfile,
      });
      setGameExe("");
    } finally {
      setSavingGame(false);
    }
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 18 }}>
      {/* Dynamic Zone Keyboard RGB Preview */}
      {canRgb && (
        <div className="card">
          <div className="card-header">
            <div className="card-title">
              <Keyboard size={14} color="#e11d48" /> {zoneCount}-Zone Keyboard RGB Matrix
            </div>
            <span className="badge ok">{zoneCount} Zones Detected</span>
          </div>

          <div
            className={draft.effect === "breathing" && draft.enabled ? "rgb-breathing" : undefined}
            style={{
              display: "grid",
              gridTemplateColumns: `repeat(${Math.min(zoneCount, 6)}, 1fr)`,
              gap: 10,
              padding: 16,
              borderRadius: 14,
              background: "#090c12",
              border: "1px solid rgba(255,255,255,0.07)",
              marginBottom: 16,
              ["--rgb-speed" as string]: `${Math.max(1.2, 4.5 - (draft.speed_pct / 100) * 3.0).toFixed(1)}s`,
            }}
          >
            {normalizedZones.map((zoneColor, idx) => {
              const c = zoneCss(idx);
              const isSel = safeSelected === idx;
              return (
                <button
                  key={idx}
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
                  <span style={{ fontSize: 12, fontWeight: 600 }}>Zone {idx + 1}</span>
                  <span className="mono" style={{ fontSize: 10.5, opacity: 0.78 }}>
                    {toHex(zoneColor).toUpperCase()}
                  </span>
                </button>
              );
            })}
          </div>

          {/* Color Picker & Effects */}
          <div className="grid-2">
            <div>
              <div style={{ fontSize: 12, color: "#94a3b8", marginBottom: 8 }}>
                Active Zone Color (Zone {safeSelected + 1})
              </div>
              <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                {SWATCHES.map((s, i) => (
                  <button
                    key={i}
                    type="button"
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
                  value={toHex(normalizedZones[safeSelected] ?? DEFAULT_COLOR)}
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
                {effects.map((eff) => (
                  <button
                    key={eff}
                    type="button"
                    className={`btn ${draft.effect === eff ? "btn-primary" : ""}`}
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
                onChange={(e) => void commit({ ...draft, speed_pct: Number(e.target.value) })}
              />
            </div>
          </div>
        </div>
      )}

      {/* Per-Game Profile Registration */}
      {canGameProfiles && (
        <div className="card">
          <div className="card-header">
            <div className="card-title">
              <Gamepad2 size={14} color="#8b5cf6" /> Per-Game Profile Rules
            </div>
            <span className="badge">profile.register_game</span>
          </div>

          <div style={{ display: "flex", gap: 10, alignItems: "center", flexWrap: "wrap" }}>
            <input
              type="text"
              placeholder="Executable name (e.g. cyber.exe or game-bin)"
              value={gameExe}
              onChange={(e) => setGameExe(e.target.value)}
              style={{
                flex: 1,
                minWidth: 220,
                padding: "8px 12px",
                borderRadius: 8,
                background: "#090c12",
                border: "1px solid rgba(255,255,255,0.1)",
                color: "#f8fafc",
                fontSize: 12.5,
              }}
            />
            <select
              value={gameProfile}
              onChange={(e) => setGameProfile(e.target.value as PerformanceProfile)}
              style={{
                padding: "8px 12px",
                borderRadius: 8,
                background: "#090c12",
                border: "1px solid rgba(255,255,255,0.1)",
                color: "#f8fafc",
                fontSize: 12.5,
              }}
            >
              {supportedProfiles.map((p) => (
                <option key={p} value={p}>
                  {p.charAt(0).toUpperCase() + p.slice(1)}
                </option>
              ))}
            </select>
            <button
              type="button"
              className="btn btn-primary"
              disabled={savingGame || !gameExe.trim()}
              onClick={() => void handleAddGame()}
            >
              <Plus size={13} /> {savingGame ? "Saving..." : "Register Rule"}
            </button>
          </div>
        </div>
      )}
    </div>
  );
};
