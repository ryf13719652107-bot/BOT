"use client";

import { useEffect, useState, useCallback } from "react";
import { api } from "@/lib/api";
import type { RiskConfig, TelemetrySummary } from "@/lib/types";

export default function RiskPage() {
  const [config, setConfig] = useState<RiskConfig | null>(null);
  const [telemetry, setTelemetry] = useState<TelemetrySummary | null>(null);
  const [editing, setEditing] = useState(false);
  const [form, setForm] = useState<RiskConfig>({
    max_slippage_pct: 2,
    daily_loss_limit_usdc: 500,
    single_order_max_usdc: 100,
    per_market_position_limit_usdc: 500,
    circuit_breaker_enabled: true,
  });

  const fetchData = useCallback(async () => {
    try {
      const [c, t] = await Promise.all([api.getRiskConfig(), api.getTelemetry()]);
      setConfig(c);
      setForm(c);
      setTelemetry(t);
    } catch {
      // API not ready
    }
  }, []);

  useEffect(() => {
    fetchData();
    const interval = setInterval(fetchData, 3000);
    return () => clearInterval(interval);
  }, [fetchData]);

  const handleSave = async () => {
    await api.updateRiskConfig(form);
    setConfig(form);
    setEditing(false);
  };

  const avgLatencyMs = telemetry?.avg_latency_us ? (telemetry.avg_latency_us / 1000).toFixed(1) : "—";
  const avgSlippage = telemetry?.avg_slippage_pct ? `${telemetry.avg_slippage_pct.toFixed(3)}%` : "—";

  const latencyData = telemetry?.recent_records?.map((r) => {
    const ms = r.t4_filled_us ? (r.t4_filled_us - r.t1_signal_captured_us) / 1000 : 0;
    return ms;
  }) || [];

  const maxLatency = Math.max(...latencyData, 100);

  return (
    <div className="space-y-6">
      <div className="flex items-center justify-between">
        <div>
          <h2 className="text-xl font-bold text-white tracking-wide">风控与遥测</h2>
          <p className="text-gray-500 text-sm mt-1">管理全局风控参数，查看延迟与滑点走势</p>
        </div>
        <div className="flex gap-3">
          {!editing ? (
            <button
              onClick={() => setEditing(true)}
              className="px-5 py-2.5 bg-neon-cyan/10 border border-neon-cyan/30 text-neon-cyan rounded-lg text-sm font-medium hover:bg-neon-cyan/20 transition-all"
            >
              编辑风控参数
            </button>
          ) : (
            <>
              <button
                onClick={handleSave}
                className="px-5 py-2.5 bg-neon-green text-cyber-bg rounded-lg text-sm font-bold hover:opacity-90 transition-all"
              >
                保存配置
              </button>
              <button
                onClick={() => { setEditing(false); if (config) setForm(config); }}
                className="px-5 py-2.5 bg-cyber-bg border border-cyber-border text-gray-400 rounded-lg text-sm hover:text-gray-200 transition-all"
              >
                取消
              </button>
            </>
          )}
        </div>
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-3 gap-4">
        <div className="bg-cyber-card border border-cyber-border rounded-xl p-5">
          <h3 className="text-xs text-gray-500 mb-3 tracking-wide">平均延迟 (24h)</h3>
          <div className="text-3xl font-mono text-neon-cyan font-bold">{avgLatencyMs} <span className="text-sm text-gray-500">ms</span></div>
          <p className="text-xs text-gray-600 mt-2">t4 - t1 端到端延迟</p>
        </div>
        <div className="bg-cyber-card border border-cyber-border rounded-xl p-5">
          <h3 className="text-xs text-gray-500 mb-3 tracking-wide">平均滑点 (24h)</h3>
          <div className={`text-3xl font-mono font-bold ${telemetry?.avg_slippage_pct && telemetry.avg_slippage_pct > 1 ? "text-neon-red" : "text-neon-green"}`}>
            {avgSlippage}
          </div>
          <p className="text-xs text-gray-600 mt-2">预期价 vs 实际成交价偏差</p>
        </div>
        <div className="bg-cyber-card border border-cyber-border rounded-xl p-5">
          <h3 className="text-xs text-gray-500 mb-3 tracking-wide">熔断状态</h3>
          <div className="flex items-center gap-3 mt-2">
            <span className={`w-3 h-3 rounded-full ${config?.circuit_breaker_enabled ? "bg-neon-green" : "bg-gray-600"}`} />
            <span className={`text-lg font-bold ${config?.circuit_breaker_enabled ? "text-neon-green" : "text-gray-500"}`}>
              {config?.circuit_breaker_enabled ? "已启用" : "已禁用"}
            </span>
          </div>
        </div>
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
        <div className="bg-cyber-card border border-cyber-border rounded-xl p-5">
          <h3 className="text-sm font-semibold text-gray-300 mb-4 tracking-wide">延迟走势图 (最近记录)</h3>
          {latencyData.length > 0 ? (
            <div className="space-y-1">
              {latencyData.slice(-20).map((ms, i) => (
                <div key={i} className="flex items-center gap-2">
                  <span className="text-xs text-gray-600 w-6">{latencyData.length - i}</span>
                  <div className="flex-1 h-4 bg-cyber-bg rounded-sm overflow-hidden">
                    <div
                      className={`h-full rounded-sm transition-all ${ms < 50 ? "bg-neon-green" : ms < 100 ? "bg-neon-yellow" : "bg-neon-red"}`}
                      style={{ width: `${Math.min((ms / maxLatency) * 100, 100)}%` }}
                    />
                  </div>
                  <span className="text-xs font-mono text-gray-500 w-16 text-right">{ms > 0 ? `${ms.toFixed(0)}ms` : "—"}</span>
                </div>
              ))}
            </div>
          ) : (
            <p className="text-gray-600 text-sm py-8 text-center">暂无遥测数据</p>
          )}
        </div>

        <div className="bg-cyber-card border border-cyber-border rounded-xl p-5 space-y-4">
          <h3 className="text-sm font-semibold text-gray-300 tracking-wide">全局风控参数</h3>

          <div className="space-y-3">
            <Field
              label="最大滑点 (%)"
              value={form.max_slippage_pct}
              editing={editing}
              onChange={(v) => setForm({ ...form, max_slippage_pct: v })}
              unit="%"
            />
            <Field
              label="每日亏损红线 (USDC)"
              value={form.daily_loss_limit_usdc}
              editing={editing}
              onChange={(v) => setForm({ ...form, daily_loss_limit_usdc: v })}
              unit="$"
            />
            <Field
              label="单笔订单上限 (USDC)"
              value={form.single_order_max_usdc}
              editing={editing}
              onChange={(v) => setForm({ ...form, single_order_max_usdc: v })}
              unit="$"
            />
            <Field
              label="单市场持仓上限 (USDC)"
              value={form.per_market_position_limit_usdc}
              editing={editing}
              onChange={(v) => setForm({ ...form, per_market_position_limit_usdc: v })}
              unit="$"
            />
            <div className="flex items-center justify-between py-2">
              <span className="text-sm text-gray-400">熔断开关</span>
              {editing ? (
                <label className="relative inline-flex items-center cursor-pointer">
                  <input
                    type="checkbox"
                    checked={form.circuit_breaker_enabled}
                    onChange={(e) => setForm({ ...form, circuit_breaker_enabled: e.target.checked })}
                    className="sr-only peer"
                  />
                  <div className="w-9 h-5 bg-gray-700 peer-focus:ring-1 peer-focus:ring-neon-cyan rounded-full peer peer-checked:after:translate-x-full rtl:peer-checked:after:-translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:start-[2px] after:bg-white after:rounded-full after:h-4 after:w-4 after:transition-all peer-checked:bg-neon-cyan" />
                </label>
              ) : (
                <span className={form.circuit_breaker_enabled ? "text-neon-green text-sm" : "text-gray-600 text-sm"}>
                  {form.circuit_breaker_enabled ? "启用" : "禁用"}
                </span>
              )}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}

function Field({
  label,
  value,
  editing,
  onChange,
  unit,
}: {
  label: string;
  value: number;
  editing: boolean;
  onChange: (v: number) => void;
  unit: string;
}) {
  return (
    <div className="flex items-center justify-between py-1.5">
      <span className="text-sm text-gray-400">{label}</span>
      {editing ? (
        <div className="flex items-center gap-2">
          <input
            type="number"
            value={value}
            onChange={(e) => onChange(+e.target.value)}
            className="w-24 bg-cyber-bg border border-cyber-border rounded px-3 py-1.5 text-sm text-gray-200 text-right focus:border-neon-cyan outline-none transition-all"
          />
          <span className="text-xs text-gray-600 w-4">{unit}</span>
        </div>
      ) : (
        <span className="text-neon-cyan font-mono text-sm">{value}{unit}</span>
      )}
    </div>
  );
}
