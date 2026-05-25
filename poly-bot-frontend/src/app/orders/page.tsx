"use client";

import { useEffect, useState, useCallback } from "react";
import { api } from "@/lib/api";
import type { TelemetryRecord } from "@/lib/types";

export default function OrdersPage() {
  const [records, setRecords] = useState<TelemetryRecord[]>([]);

  const fetchOrders = useCallback(async () => {
    try {
      const t = await api.getTelemetry();
      setRecords(t.recent_records || []);
    } catch {
      // API not ready
    }
  }, []);

  useEffect(() => {
    fetchOrders();
    const interval = setInterval(fetchOrders, 2000);
    return () => clearInterval(interval);
  }, [fetchOrders]);

  const formatLatency = (t1: number, t4: number) => {
    if (!t4) return "进行中...";
    const ms = (t4 - t1) / 1000;
    if (ms < 1000) return `${ms.toFixed(1)} ms`;
    return `${(ms / 1000).toFixed(2)} s`;
  };

  const formatAddr = (addr: string) =>
    addr.length > 12 ? `${addr.slice(0, 6)}...${addr.slice(-4)}` : addr;

  const statusLabel = (t4: number) => {
    if (!t4) return { label: "撮合中", color: "text-neon-yellow" };
    return { label: "已成交", color: "text-neon-green" };
  };

  return (
    <div className="space-y-6">
      <div className="flex items-center justify-between">
        <div>
          <h2 className="text-xl font-bold text-white tracking-wide">活动订单追踪</h2>
          <p className="text-gray-500 text-sm mt-1">实时监控发送中、撮合中的订单状态</p>
        </div>
        <div className="flex items-center gap-4">
          <div className="text-right">
            <div className="text-xs text-gray-500">今日订单</div>
            <div className="text-neon-cyan font-mono font-bold">{records.length}</div>
          </div>
        </div>
      </div>

      <div className="bg-cyber-card border border-cyber-border rounded-xl overflow-hidden">
        <table className="w-full">
          <thead>
            <tr className="border-b border-cyber-border text-left">
              <th className="px-5 py-3 text-xs text-gray-500 font-medium">订单 ID</th>
              <th className="px-5 py-3 text-xs text-gray-500 font-medium">目标地址</th>
              <th className="px-5 py-3 text-xs text-gray-500 font-medium">市场</th>
              <th className="px-5 py-3 text-xs text-gray-500 font-medium">预期价</th>
              <th className="px-5 py-3 text-xs text-gray-500 font-medium">成交价</th>
              <th className="px-5 py-3 text-xs text-gray-500 font-medium">滑点</th>
              <th className="px-5 py-3 text-xs text-gray-500 font-medium">延迟</th>
              <th className="px-5 py-3 text-xs text-gray-500 font-medium">状态</th>
            </tr>
          </thead>
          <tbody>
            {records.length === 0 ? (
              <tr>
                <td colSpan={8} className="px-5 py-12 text-center text-gray-600 text-sm">
                  暂无活动订单，启动引擎后将在此显示实时订单
                </td>
              </tr>
            ) : (
              records.map((r) => {
                const st = statusLabel(r.t4_filled_us);
                return (
                  <tr key={r.order_id} className="border-b border-cyber-border/50 hover:bg-cyber-surface/50 transition-colors">
                    <td className="px-5 py-3 text-xs font-mono text-gray-400 truncate max-w-[140px]">
                      {formatAddr(r.order_id)}
                    </td>
                    <td className="px-5 py-3 text-xs font-mono text-gray-500">
                      {formatAddr(r.target_address)}
                    </td>
                    <td className="px-5 py-3 text-xs text-gray-400 truncate max-w-[120px]">
                      {r.market ? formatAddr(r.market) : "—"}
                    </td>
                    <td className="px-5 py-3 text-sm text-gray-300">${r.expected_price.toFixed(3)}</td>
                    <td className="px-5 py-3 text-sm text-gray-300">
                      {r.actual_price > 0 ? `$${r.actual_price.toFixed(3)}` : "—"}
                    </td>
                    <td className="px-5 py-3">
                      <span
                        className={`text-xs font-medium ${
                          r.slippage_pct > 1 ? "text-neon-red" : "text-neon-green"
                        }`}
                      >
                        {r.slippage_pct > 0 ? `${r.slippage_pct.toFixed(2)}%` : "—"}
                      </span>
                    </td>
                    <td className="px-5 py-3 text-xs font-mono text-neon-cyan">
                      {formatLatency(r.t1_signal_captured_us, r.t4_filled_us)}
                    </td>
                    <td className="px-5 py-3">
                      <span className={`text-xs font-medium ${st.color}`}>
                        {st.label}
                      </span>
                    </td>
                  </tr>
                );
              })
            )}
          </tbody>
        </table>
      </div>
    </div>
  );
}
