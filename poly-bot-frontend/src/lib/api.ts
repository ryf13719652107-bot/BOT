const BASE = "";

async function request<T>(url: string, options?: RequestInit): Promise<T> {
  const res = await fetch(`${BASE}${url}`, {
    headers: { "Content-Type": "application/json" },
    ...options,
  });
  if (!res.ok) {
    throw new Error(`HTTP ${res.status}: ${res.statusText}`);
  }
  const text = await res.text();
  if (!text) {
    return undefined as unknown as T;
  }
  return JSON.parse(text) as T;
}

export const api = {
  getStatus: () =>
    request<import("./types").EngineStatus>("/api/status"),

  startEngine: () =>
    request<void>("/api/engine/start", { method: "POST" }),

  pauseEngine: () =>
    request<void>("/api/engine/pause", { method: "POST" }),

  resumeEngine: () =>
    request<void>("/api/engine/resume", { method: "POST" }),

  killSwitch: () =>
    request<void>("/api/engine/kill", { method: "POST" }),

  listTargets: () =>
    request<import("./types").Target[]>("/api/targets"),

  addTarget: (data: Record<string, unknown>) =>
    request<import("./types").Target>("/api/targets", {
      method: "POST",
      body: JSON.stringify(data),
    }),

  updateTarget: (id: string, data: Record<string, unknown>) =>
    request<void>(`/api/targets/${id}`, {
      method: "PUT",
      body: JSON.stringify(data),
    }),

  deleteTarget: (id: string) =>
    request<void>(`/api/targets/${id}`, { method: "DELETE" }),

  toggleTarget: (id: string) =>
    request<void>(`/api/targets/${id}/toggle`, { method: "POST" }),

  getRiskConfig: () =>
    request<import("./types").RiskConfig>("/api/risk"),

  updateRiskConfig: (data: import("./types").RiskConfig) =>
    request<void>("/api/risk", {
      method: "PUT",
      body: JSON.stringify(data),
    }),

  getTelemetry: () =>
    request<import("./types").TelemetrySummary>("/api/telemetry"),
};
