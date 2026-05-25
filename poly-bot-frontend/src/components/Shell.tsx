"use client";

import { usePathname } from "next/navigation";
import Link from "next/link";

const navItems = [
  { href: "/", label: "仪表盘", icon: "◇" },
  { href: "/targets", label: "目标管理", icon: "◎" },
  { href: "/orders", label: "活动订单", icon: "◈" },
  { href: "/risk", label: "风控遥测", icon: "◆" },
];

export default function Shell({ children }: { children: React.ReactNode }) {
  const pathname = usePathname();

  return (
    <div className="flex h-screen overflow-hidden">
      <aside className="w-60 bg-cyber-card border-r border-cyber-border flex flex-col shrink-0">
        <div className="px-5 py-6 border-b border-cyber-border">
          <h1 className="text-neon-cyan text-lg font-bold tracking-widest">
            POLY BOT
          </h1>
          <p className="text-xs text-gray-500 mt-1 tracking-wide">
            V2.0 跟单引擎
          </p>
        </div>
        <nav className="flex-1 py-4 px-3 space-y-1">
          {navItems.map((item) => (
            <Link
              key={item.href}
              href={item.href}
              className={`flex items-center gap-3 px-4 py-2.5 rounded-lg text-sm font-medium transition-all duration-200 ${
                pathname === item.href
                  ? "bg-neon-cyan/10 text-neon-cyan border border-neon-cyan/20"
                  : "text-gray-400 hover:text-gray-200 hover:bg-cyber-surface"
              }`}
            >
              <span className="text-base">{item.icon}</span>
              {item.label}
            </Link>
          ))}
        </nav>
        <div className="px-5 py-4 border-t border-cyber-border">
          <div className="flex items-center gap-2">
            <div className="w-2 h-2 rounded-full bg-neon-green animate-pulse" />
            <span className="text-xs text-gray-500">系统运行中</span>
          </div>
        </div>
      </aside>
      <main className="flex-1 overflow-auto p-6">{children}</main>
    </div>
  );
}
