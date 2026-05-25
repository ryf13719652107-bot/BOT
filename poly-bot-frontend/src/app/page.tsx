"use client";

import { useEffect, useState, useCallback } from "react";
import { api } from "@/lib/api";
import type { EngineStatus } from "@/lib/types";

export default function Dashboard() {
  const [status, setStatus] = useState<EngineStatus | null>(null);
  const [loading, setLoading] = useState(true);

  const fetchStatus = useCallback(async () => {
    try {
      const s = await api.getStatus();
      setStatus(s);
    } catch {
      // API not ready yet
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    fetchStatus();
    const interval = setInterval(fetchStatus, 2000);
    return () => clearInterval(interval);
  }, [fetchStatus]);

  const stateColor = {
    Running: "text-neon-green",
    Paused: "text-neon-yellow",
    CircuitBroken: "text-neon-red",
  };

  const stateLabel = {
    Running: "运行中",
    Paused: "已暂停",
    CircuitBroken: "已熔断",
  };

  const stateIcon = {
    Running: "◆",
    Paused: "◇",
    CircuitBroken: "◈",
  };

  const formatUptime = (secs: number) => {
    const h = Math.floor(secs / 3600);
    const m = Math.floor((secs % 3600) / 60);
    const s = secs % 60;
    return `${h.toString().padStart(2, "0")}:${m.toString().padStart(2, "0")}:${s.toString().padStart(2, "0")}`;
  };

  return (
    <div className="space-y-6">
      <div className="flex items-center justify-between">
        <div>
          <h2 className="text-xl font-bold text-white tracking-wide">系统仪表盘</h2>
          <p className="text-gray-500 text-sm mt-1">实时监控引擎状态与交易数据</p>
        </div>
        {status && (
          <div className="flex items-center gap-3">
            <span className={`text-2xl ${stateColor[status.state]}`}>
              {stateIcon[status.state]}
            </span>
            <span className={`text-lg font-bold ${stateColor[status.state]}`}>
              {stateLabel[status.state]}
            </span>
          </div>
        )}
      </div>

      <div className="grid grid-cols-2 lg:grid-cols-4 gap-4">
        <StatCard
          label="活跃目标"
          value={status?.active_targets ?? "-"}
          unit="个地址"
          icon="◎"
          color="text-neon-cyan"
        />
        <StatCard
          label="WS 链路数"
          value={status?.ws_connections ?? "-"}
          unit="条连接"
          icon="◈"
          color="text-neon-purple"
        />
        <StatCard
          label="今日订单"
          value={status?.orders_today ?? "-"}
          unit="笔"
          icon="◆"
          color="text-neon-yellow"
        />
        <StatCard
          label="今日盈亏"
          value={status ? `$${status.daily_pnl.toFixed(2)}` : "-"}
          unit="USDC"
          icon={status && status.daily_pnl >= 0 ? "▲" : "▼"}
          color={status && status.daily_pnl >= 0 ? "text-neon-green" : "text-neon-red"}
        />
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
        <div className="bg-cyber-card border border-cyber-border rounded-xl p-5">
          <h3 className="text-sm font-semibold text-gray-300 mb-4 tracking-wide">
            引擎控制
          </h3>
          <div className="flex gap-3">
            <button
              onClick={() => api.startEngine()}
              className="px-5 py-2.5 bg-neon-green/10 border border-neon-green/30 text-neon-green rounded-lg text-sm font-medium hover:bg-neon-green/20 transition-all"
            >
              ▶ 启动
            </button>
            <button
              onClick={() => api.pauseEngine()}
              className="px-5 py-2.5 bg-neon-yellow/10 border border-neon-yellow/30 text-neon-yellow rounded-lg text-sm font-medium hover:bg-neon-yellow/20 transition-all"
            >
              ⏸ 暂停
            </button>
            <button
              onClick={() => api.resumeEngine()}
              className="px-5 py-2.5 bg-neon-cyan/10 border border-neon-cyan/30 text-neon-cyan rounded-lg text-sm font-medium hover:bg-neon-cyan/20 transition-all"
            >
              ↻ 恢复
            </button>
            <button
              onClick={() => {
                if (confirm("确定要触发紧急熔断吗？将立即停止所有跟单！")) {
                  api.killSwitch();
                }
              }}
              className="px-5 py-2.5 bg-neon-red/10 border border-neon-red/30 text-neon-red rounded-lg text-sm font-medium hover:bg-neon-red/20 transition-all"
            >
              ⬟ 紧急熔断
            </button>
          </div>
        </div>

        <div className="bg-cyber-card border border-cyber-border rounded-xl p-5">
          <h3 className="text-sm font-semibold text-gray-300 mb-4 tracking-wide">
            运行时间
          </h3>
          <div className="text-3xl font-mono text-neon-cyan tracking-wider">
            {status ? formatUptime(status.uptime_secs) : "--:--:--"}
          </div>
          <p className="text-xs text-gray-500 mt-2">
            {status ? new Date(Date.now() - status.uptime_secs * 1000).toLocaleString("zh-CN") : "未启动"}
          </p>
        </div>
      </div>
    </div>
  );
}

function StatCard({
  label,
  value,
  unit,
  icon,
  color,
}: {
  label: string;
  value: string | number;
  unit: string;
  icon: string;
  color: string;
}) {
  return (
    <div className="bg-cyber-card border border-cyber-border rounded-xl p-5 hover:border-neon-cyan/30 transition-all">
      <div className="flex items-center justify-between mb-3">
        <span className="text-xs text-gray-500 tracking-wide">{label}</span>
        <span className={`text-lg ${color}`}>{icon}</span>
      </div>
      <div className={`text-2xl font-bold ${color} tracking-tight`}>
        {value}
      </div>
      <div className="text-xs text-gray-600 mt-1">{unit}</div>
    </div>
  );
}
