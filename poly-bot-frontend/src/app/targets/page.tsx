"use client";

import { useEffect, useState, useCallback } from "react";
import { api } from "@/lib/api";
import type { Target } from "@/lib/types";

export default function TargetsPage() {
  const [targets, setTargets] = useState<Target[]>([]);
  const [showForm, setShowForm] = useState(false);
  const [modeType, setModeType] = useState<"FixedRatio" | "VirtualEquity">("FixedRatio");
  const [orderType, setOrderType] = useState<"IOC" | "GTC">("IOC");
  const [form, setForm] = useState({
    address: "",
    label: "",
    ratio: 0.02,
    target_virtual_capital: 50000,
    my_capital: 5000,
    leverage: 1,
    per_market_pos: 500,
    max_slippage: 2,
  });

  const fetchTargets = useCallback(async () => {
    try {
      const t = await api.listTargets();
      setTargets(t);
    } catch {
      // API not ready
    }
  }, []);

  useEffect(() => {
    fetchTargets();
    const interval = setInterval(fetchTargets, 3000);
    return () => clearInterval(interval);
  }, [fetchTargets]);

  const handleAdd = async () => {
    const base = {
      address: form.address,
      label: form.label,
      mode_type: modeType === "FixedRatio" ? "fixed_ratio" : "virtual_equity",
      ratio: modeType === "FixedRatio" ? form.ratio : undefined,
      target_virtual_capital: modeType === "VirtualEquity" ? form.target_virtual_capital : undefined,
      my_capital: modeType === "VirtualEquity" ? form.my_capital : undefined,
      leverage: modeType === "VirtualEquity" ? form.leverage : undefined,
      order_type: orderType,
    };
    await api.addTarget(base);
    setShowForm(false);
    fetchTargets();
  };

  const handleToggle = async (id: string) => {
    await api.toggleTarget(id);
    fetchTargets();
  };

  const handleDelete = async (id: string) => {
    if (!confirm("确定删除此目标地址？")) return;
    await api.deleteTarget(id);
    fetchTargets();
  };

  const modeLabel = (t: Target) => {
    if ("FixedRatio" in t.mode) return `固定比例 ${((t.mode as { FixedRatio: { ratio: number } }).FixedRatio.ratio * 100).toFixed(0)}%`;
    const ve = (t.mode as { VirtualEquity: { target_virtual_capital: number; my_capital: number; leverage: number } }).VirtualEquity;
    return `虚拟本金 ${ve.leverage}x`;
  };

  const orderTypeLabel = (t: Target) => {
    switch (t.order_type) {
      case "IOC": return "市价";
      case "GTC": return "限价";
      case "FOK": return "FOK";
      default: return t.order_type;
    }
  };

  return (
    <div className="space-y-6">
      <div className="flex items-center justify-between">
        <div>
          <h2 className="text-xl font-bold text-white tracking-wide">目标地址管理</h2>
          <p className="text-gray-500 text-sm mt-1">管理被监控的聪明钱钱包地址与跟单策略</p>
        </div>
        <button
          onClick={() => setShowForm(!showForm)}
          className="px-5 py-2.5 bg-neon-cyan/10 border border-neon-cyan/30 text-neon-cyan rounded-lg text-sm font-medium hover:bg-neon-cyan/20 transition-all"
        >
          ＋ 添加目标
        </button>
      </div>

      {showForm && (
        <div className="bg-cyber-card border border-neon-cyan/20 rounded-xl p-6 space-y-4">
          <h3 className="text-sm font-semibold text-neon-cyan">新建跟单目标</h3>
          <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
            <div>
              <label className="block text-xs text-gray-500 mb-1">钱包地址</label>
              <input
                type="text"
                value={form.address}
                onChange={(e) => setForm({ ...form, address: e.target.value })}
                placeholder="0x..."
                className="w-full bg-cyber-bg border border-cyber-border rounded-lg px-4 py-2.5 text-sm text-gray-200 focus:border-neon-cyan outline-none transition-all"
              />
            </div>
            <div>
              <label className="block text-xs text-gray-500 mb-1">标签名称</label>
              <input
                type="text"
                value={form.label}
                onChange={(e) => setForm({ ...form, label: e.target.value })}
                placeholder="如：鲸鱼-01"
                className="w-full bg-cyber-bg border border-cyber-border rounded-lg px-4 py-2.5 text-sm text-gray-200 focus:border-neon-cyan outline-none transition-all"
              />
            </div>
          </div>

          <div>
            <label className="block text-xs text-gray-500 mb-2">跟单模式</label>
            <div className="flex gap-3">
              {(["FixedRatio", "VirtualEquity"] as const).map((m) => (
                <button
                  key={m}
                  onClick={() => setModeType(m)}
                  className={`px-4 py-2 rounded-lg text-sm font-medium transition-all ${
                    modeType === m
                      ? "bg-neon-cyan/10 border border-neon-cyan text-neon-cyan"
                      : "bg-cyber-bg border border-cyber-border text-gray-400"
                  }`}
                >
                  {m === "FixedRatio" ? "单笔固定比例" : "虚拟本金比例"}
                </button>
              ))}
            </div>
          </div>

          <div>
            <label className="block text-xs text-gray-500 mb-2">下单类型</label>
            <div className="flex gap-3">
              <button
                onClick={() => setOrderType("IOC")}
                className={`px-4 py-2 rounded-lg text-sm font-medium transition-all ${
                  orderType === "IOC"
                    ? "bg-neon-cyan/10 border border-neon-cyan text-neon-cyan"
                    : "bg-cyber-bg border border-cyber-border text-gray-400"
                }`}
              >
                市价 (IOC)
              </button>
              <button
                onClick={() => setOrderType("GTC")}
                className={`px-4 py-2 rounded-lg text-sm font-medium transition-all ${
                  orderType === "GTC"
                    ? "bg-neon-cyan/10 border border-neon-cyan text-neon-cyan"
                    : "bg-cyber-bg border border-cyber-border text-gray-400"
                }`}
              >
                限价 (GTC)
              </button>
            </div>
            <p className="text-xs text-gray-600 mt-1">
              {orderType === "IOC"
                ? "市价单：立即成交能成交的部分，剩余取消，适合快速跟单"
                : "限价单：挂单等待成交，可能成交慢但价格更优"}
            </p>
          </div>

          {modeType === "FixedRatio" ? (
            <div>
              <label className="block text-xs text-gray-500 mb-1">跟单系数 (Ratio)</label>
              <input
                type="number"
                step="0.001"
                value={form.ratio}
                onChange={(e) => setForm({ ...form, ratio: +e.target.value })}
                className="w-full bg-cyber-bg border border-cyber-border rounded-lg px-4 py-2.5 text-sm text-gray-200 focus:border-neon-cyan outline-none"
              />
              <p className="text-xs text-gray-600 mt-1">例如 0.02 = 大神下注$1000，你跟$20</p>
            </div>
          ) : (
            <div className="grid grid-cols-3 gap-4">
              <div>
                <label className="block text-xs text-gray-500 mb-1">大神虚拟本金 ($)</label>
                <input
                  type="number"
                  value={form.target_virtual_capital}
                  onChange={(e) => setForm({ ...form, target_virtual_capital: +e.target.value })}
                  className="w-full bg-cyber-bg border border-cyber-border rounded-lg px-4 py-2.5 text-sm text-gray-200 focus:border-neon-cyan outline-none"
                />
              </div>
              <div>
                <label className="block text-xs text-gray-500 mb-1">我的跟单本金 ($)</label>
                <input
                  type="number"
                  value={form.my_capital}
                  onChange={(e) => setForm({ ...form, my_capital: +e.target.value })}
                  className="w-full bg-cyber-bg border border-cyber-border rounded-lg px-4 py-2.5 text-sm text-gray-200 focus:border-neon-cyan outline-none"
                />
              </div>
              <div>
                <label className="block text-xs text-gray-500 mb-1">杠杆倍数</label>
                <input
                  type="number"
                  step="0.1"
                  value={form.leverage}
                  onChange={(e) => setForm({ ...form, leverage: +e.target.value })}
                  className="w-full bg-cyber-bg border border-cyber-border rounded-lg px-4 py-2.5 text-sm text-gray-200 focus:border-neon-cyan outline-none"
                />
              </div>
            </div>
          )}

          <div className="flex gap-3">
            <button
              onClick={handleAdd}
              className="px-6 py-2.5 bg-neon-cyan text-cyber-bg rounded-lg text-sm font-bold hover:opacity-90 transition-all"
            >
              确认添加
            </button>
            <button
              onClick={() => setShowForm(false)}
              className="px-6 py-2.5 bg-cyber-bg border border-cyber-border text-gray-400 rounded-lg text-sm hover:text-gray-200 transition-all"
            >
              取消
            </button>
          </div>
        </div>
      )}

      <div className="bg-cyber-card border border-cyber-border rounded-xl overflow-hidden">
        <table className="w-full">
          <thead>
            <tr className="border-b border-cyber-border text-left">
              <th className="px-5 py-3 text-xs text-gray-500 font-medium">地址</th>
              <th className="px-5 py-3 text-xs text-gray-500 font-medium">标签</th>
              <th className="px-5 py-3 text-xs text-gray-500 font-medium">模式</th>
              <th className="px-5 py-3 text-xs text-gray-500 font-medium">下单</th>
              <th className="px-5 py-3 text-xs text-gray-500 font-medium">状态</th>
              <th className="px-5 py-3 text-xs text-gray-500 font-medium">操作</th>
            </tr>
          </thead>
          <tbody>
            {targets.length === 0 ? (
              <tr>
                <td colSpan={6} className="px-5 py-12 text-center text-gray-600 text-sm">
                  暂无监控目标，点击「添加目标」开始配置
                </td>
              </tr>
            ) : (
              targets.map((t) => (
                <tr key={t.id} className="border-b border-cyber-border/50 hover:bg-cyber-surface/50 transition-colors">
                  <td className="px-5 py-3 text-sm font-mono text-gray-300 truncate max-w-[200px]">
                    {t.address}
                  </td>
                  <td className="px-5 py-3 text-sm text-gray-300">{t.label}</td>
                  <td className="px-5 py-3 text-xs text-gray-400">{modeLabel(t)}</td>
                  <td className="px-5 py-3">
                    <span className={`inline-flex items-center text-xs font-medium px-2 py-0.5 rounded ${
                      t.order_type === "IOC"
                        ? "bg-amber-500/10 text-amber-400 border border-amber-500/20"
                        : "bg-blue-500/10 text-blue-400 border border-blue-500/20"
                    }`}>
                      {orderTypeLabel(t)}
                    </span>
                  </td>
                  <td className="px-5 py-3">
                    <span
                      className={`inline-flex items-center gap-1.5 text-xs font-medium ${
                        t.enabled ? "text-neon-green" : "text-gray-600"
                      }`}
                    >
                      <span className={`w-1.5 h-1.5 rounded-full ${t.enabled ? "bg-neon-green" : "bg-gray-600"}`} />
                      {t.enabled ? "启用" : "停用"}
                    </span>
                  </td>
                  <td className="px-5 py-3">
                    <div className="flex gap-2">
                      <button
                        onClick={() => handleToggle(t.id)}
                        className="text-xs px-3 py-1 rounded bg-cyber-bg border border-cyber-border text-gray-400 hover:text-neon-cyan hover:border-neon-cyan/40 transition-all"
                      >
                        {t.enabled ? "停用" : "启用"}
                      </button>
                      <button
                        onClick={() => handleDelete(t.id)}
                        className="text-xs px-3 py-1 rounded bg-cyber-bg border border-cyber-border text-gray-400 hover:text-neon-red hover:border-neon-red/40 transition-all"
                      >
                        删除
                      </button>
                    </div>
                  </td>
                </tr>
              ))
            )}
          </tbody>
        </table>
      </div>
    </div>
  );
}
