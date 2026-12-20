import React, { useState } from "react";
import { Check, Copy, Cpu, FileCode2, RefreshCw, Terminal } from "lucide-react";
import type { DaemonLogEntry, DoctorReport } from "../../../shared/protocol/ts/protocol";

interface DiagnosticsViewProps {
  doctor: DoctorReport | null;
  logs: DaemonLogEntry[];
  socketPath: string;
  onRefresh: () => Promise<void>;
}

export const DiagnosticsView: React.FC<DiagnosticsViewProps> = ({
  doctor,
  logs,
  socketPath,
  onRefresh,
}) => {
  const [copied, setCopied] = useState(false);

  const copyReport = async () => {
    const report = [
      "### Lomen Diagnostic Report",
      "```json",
      JSON.stringify({ socketPath, doctor, recentLogs: logs.slice(-25) }, null, 2),
      "```",
    ].join("\n");

    try {
      await navigator.clipboard.writeText(report);
      setCopied(true);
      setTimeout(() => setCopied(false), 2200);
    } catch {
      setCopied(false);
    }
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 18 }}>
      <div className="card">
        <div className="card-header">
          <div className="card-title">
            <Cpu size={14} color="#0ea5e9" /> Hardware Probe & System Identity
          </div>
          <div style={{ display: "flex", gap: 8 }}>
            <button type="button" className="btn" onClick={() => void onRefresh()}>
              <RefreshCw size={13} /> Re-Probe
            </button>
            <button type="button" className="btn btn-primary" onClick={() => void copyReport()}>
              {copied ? <Check size={13} /> : <Copy size={13} />}
              {copied ? "Copied for GitHub" : "Copy Diagnostic Report"}
            </button>
          </div>
        </div>

        {doctor ? (
          <div className="grid-2" style={{ fontSize: 12.5 }}>
            <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
              <Row label="Product Name" value={doctor.product_name} />
              <Row label="DMI Board ID" value={`${doctor.board_vendor} / ${doctor.board_name}`} />
              <Row label="OS / Kernel" value={`${doctor.os} · ${doctor.kernel_or_build}`} />
              <Row label="IPC Endpoint" value={socketPath} />
            </div>
            <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
              <Row
                label="Daemon / Protocol"
                value={`v${doctor.daemon_version} (proto ${doctor.protocol_version})`}
              />
              <Row
                label="Supported Profiles"
                value={doctor.capabilities.supported_profiles.join(", ") || "none"}
              />
              <Row
                label="GPU MUX Modes"
                value={doctor.capabilities.gpu_mux_modes.join(", ") || "none"}
              />
              <Row
                label="RGB Zones"
                value={`${doctor.capabilities.rgb_zones}`}
              />
            </div>
          </div>
        ) : (
          <div style={{ color: "#64748b", fontSize: 13 }}>
            Waiting for `system.doctor` response...
          </div>
        )}

        {doctor && doctor.warnings.length > 0 && (
          <div style={{ marginTop: 14, display: "flex", flexDirection: "column", gap: 6 }}>
            {doctor.warnings.map((w, i) => (
              <div
                key={i}
                style={{
                  padding: "8px 12px",
                  borderRadius: 8,
                  background: "rgba(245, 158, 11, 0.1)",
                  border: "1px solid rgba(245, 158, 11, 0.3)",
                  color: "#fcd34d",
                  fontSize: 12,
                }}
              >
                {w}
              </div>
            ))}
          </div>
        )}
      </div>

      {/* Active Hardware Adapters */}
      <div className="card">
        <div className="card-header">
          <div className="card-title">
            <FileCode2 size={14} color="#10b981" /> Active Hardware Adapters
          </div>
          <span className="badge mono">{doctor?.active_adapters.length ?? 0} adapters</span>
        </div>

        <div style={{ display: "flex", flexWrap: "wrap", gap: 8 }}>
          {(doctor?.active_adapters ?? []).map((adapter) => (
            <span key={adapter} className="badge ok mono">
              {adapter}
            </span>
          ))}
        </div>
      </div>

      {/* Live Daemon IPC & Watchdog Logs */}
      <div className="card">
        <div className="card-header">
          <div className="card-title">
            <Terminal size={14} color="#e11d48" /> Active Daemon & IPC Logs
          </div>
          <span className="badge mono">{logs.length} entries</span>
        </div>

        <div
          className="mono"
          style={{
            maxHeight: 220,
            overflowY: "auto",
            background: "#080a0f",
            border: "1px solid rgba(255,255,255,0.06)",
            borderRadius: 10,
            padding: 12,
            fontSize: 11.5,
            lineHeight: 1.6,
            userSelect: "text",
          }}
        >
          {logs.map((entry, idx) => (
            <div key={idx}>
              <span style={{ color: "#64748b" }}>{entry.timestamp.slice(11, 19)}</span>{" "}
              <span
                style={{
                  color:
                    entry.level === "ERROR"
                      ? "#fb7185"
                      : entry.level === "WARN"
                        ? "#fbbf24"
                        : "#38bdf8",
                }}
              >
                [{entry.level}]
              </span>{" "}
              <span style={{ color: "#a78bfa" }}>{entry.target}:</span>{" "}
              <span style={{ color: "#e2e8f0" }}>{entry.message}</span>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
};

const Row: React.FC<{ label: string; value: string }> = ({ label, value }) => (
  <div
    style={{
      display: "flex",
      justifyContent: "space-between",
      gap: 12,
      padding: "6px 0",
      borderBottom: "1px solid rgba(255,255,255,0.05)",
    }}
  >
    <span style={{ color: "#94a3b8" }}>{label}</span>
    <span className="mono" style={{ color: "#f8fafc", textAlign: "right" }}>
      {value}
    </span>
  </div>
);
