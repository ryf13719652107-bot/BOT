export interface EngineStatus {
  state: "Running" | "Paused" | "CircuitBroken";
  uptime_secs: number;
  active_targets: number;
  ws_connections: number;
  orders_today: number;
  daily_pnl: number;
  last_signal_us: number | null;
}

export interface Target {
  id: string;
  address: string;
  label: string;
  enabled: boolean;
  mode: FollowMode;
  order_type: "GTC" | "GTD" | "FOK" | "IOC";
  risk_override: PerTargetRisk | null;
}

export type FollowMode =
  | { FixedRatio: { ratio: number } }
  | {
      VirtualEquity: {
        target_virtual_capital: number;
        my_capital: number;
        leverage: number;
      };
    };

export interface PerTargetRisk {
  per_market_position_limit_usdc: number;
  max_slippage_pct: number;
}

export interface RiskConfig {
  max_slippage_pct: number;
  daily_loss_limit_usdc: number;
  single_order_max_usdc: number;
  per_market_position_limit_usdc: number;
  circuit_breaker_enabled: boolean;
}

export interface TelemetryRecord {
  order_id: string;
  target_address: string;
  market: string;
  t1_signal_captured_us: number;
  t2_parsed_us: number;
  t3_order_sent_us: number;
  t4_filled_us: number;
  expected_price: number;
  actual_price: number;
  slippage_pct: number;
}

export interface TelemetrySummary {
  avg_latency_us: number;
  avg_slippage_pct: number;
  recent_records: TelemetryRecord[];
}

export interface Position {
  market: string;
  asset_id: string;
  side: string;
  size: number;
  avg_price: number;
  unrealized_pnl: number;
}
