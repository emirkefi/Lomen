// Frozen TypeScript JSON-RPC 2.0 protocol contract mirroring `shared/protocol/src/lib.rs`.

export type PerformanceProfile = "eco" | "balanced" | "performance";
export type FanMode = "auto" | "max" | "manual" | "curve";
export type BottleneckFlag =
  | "THERMAL_THROTTLE"
  | "POWER_LIMIT"
  | "VRAM_LIMIT"
  | "FAN_STALL";
export type GpuMuxMode = "hybrid" | "dedicated" | "integrated";
export type RgbEffect = "static" | "breathing" | "wave" | "off";

export interface FanCurvePoint {
  temp_c: number;
  duty_pct: number;
}

export interface FanCurve {
  points: FanCurvePoint[];
  hysteresis_c: number;
}

export interface FanConfig {
  mode: FanMode;
  manual_cpu_pct: number;
  manual_gpu_pct: number;
  cpu_curve: FanCurve;
  gpu_curve: FanCurve;
}

export interface RgbColor {
  r: number;
  g: number;
  b: number;
}

export interface LightingConfig {
  enabled: boolean;
  effect: RgbEffect;
  brightness_pct: number;
  speed_pct: number;
  zones: RgbColor[];
}

export interface GameProfileRule {
  id: string;
  executable: string;
  profile: PerformanceProfile;
  fan_mode?: FanMode | null;
  cpu_pl1_watts?: number | null;
}

export type WatchdogState =
  | "healthy"
  | { safety_override: { reason: string } };

export interface TelemetryFrame {
  timestamp: string;
  cpu_temp_c: number;
  cpu_load_pct: number;
  cpu_power_w: number;
  cpu_freq_mhz: number;
  gpu_temp_c: number;
  gpu_load_pct: number;
  gpu_power_w: number;
  gpu_clock_mhz: number;
  gpu_vram_used_mb: number;
  gpu_vram_total_mb: number;
  fan_cpu_rpm: number;
  fan_gpu_rpm: number;
  fan_cpu_duty_pct: number;
  fan_gpu_duty_pct: number;
  system_power_w: number;
  battery_pct: number;
  ac_connected: boolean;
  profile: PerformanceProfile;
  fan_mode: FanMode;
  bottlenecks: BottleneckFlag[];
  watchdog: WatchdogState;
}

export interface CapabilityManifest {
  mock_mode: boolean;
  os: string;
  active_adapters: string[];
  supported_profiles: PerformanceProfile[];
  fan_rpm_read: boolean;
  fan_manual_control: boolean;
  fan_curve_control: boolean;
  cpu_tdp_control: boolean;
  cpu_tdp_min_w: number;
  cpu_tdp_max_w: number;
  gpu_telemetry: boolean;
  gpu_mux_modes: GpuMuxMode[];
  battery_charge_limit: boolean;
  rgb_zones: number;
  rgb_effects: RgbEffect[];
  game_profiles: boolean;
}

export interface PowerConfig {
  cpu_pl1_watts: number;
  cpu_pl2_watts: number;
  min_watts: number;
  max_watts: number;
  battery_charge_limit_enabled: boolean;
  battery_charge_limit_pct: number;
  backend: string;
}

export interface GpuStatus {
  name: string;
  driver: string;
  current_mode: GpuMuxMode;
  pending_mode: GpuMuxMode | null;
  reboot_required: boolean;
  mux_backend: string;
  supported_modes: GpuMuxMode[];
}

export interface DoctorReport {
  daemon_version: string;
  protocol_version: string;
  os: string;
  kernel_or_build: string;
  board_vendor: string;
  board_name: string;
  product_name: string;
  active_adapters: string[];
  capabilities: CapabilityManifest;
  warnings: string[];
}

export interface DaemonLogEntry {
  timestamp: string;
  level: string;
  target: string;
  message: string;
}

// --- Typed RPC parameter interfaces ---

export interface TelemetrySubscribeParams {
  interval_ms?: number;
}

export interface TelemetryGetHistoryParams {
  seconds?: number;
}

export interface ControlSetProfileParams {
  profile: PerformanceProfile;
}

export interface ControlSetFanCurveParams {
  config: FanConfig;
}

export interface ControlSetCpuTdpParams {
  pl1_watts: number;
  pl2_watts?: number | null;
}

export interface ControlSetBatteryLimitParams {
  enabled: boolean;
  limit_pct: number;
}

export interface ControlSetGpuMuxParams {
  mode: GpuMuxMode;
}

export interface ControlSetRgbParams {
  config: LightingConfig;
}

export interface ProfileRegisterGameParams {
  rule: GameProfileRule;
}

export interface LogsRecentParams {
  limit?: number;
}
