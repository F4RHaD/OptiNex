// Shared DTO types mirroring src-tauri/src/dto.rs (single source of truth).
export type FlowSide = "individual" | "legal" | "combined";
export type PriceBasis = "last" | "close";
export type SideFilter = "all" | "call" | "put";
export type RefreshRate = "sec15" | "sec30" | "sec60" | "sec120";

export interface Settings {
  avg_days: number;
  momentum_window_min: number;
  flow_side: FlowSide;
  min_option_value_toman: number;
  side_filter: SideFilter;
  price_basis: PriceBasis;
  refresh_secs: RefreshRate;
  min_per_capita_ratio: number;
  min_buyer_power: number;
  min_volume_jump: number;
}

export type ConnState = "online" | "offline" | "degraded" | "market_closed";
export type SignalKind = "call_strong" | "call" | "put_strong" | "put" | "neutral";

export interface UnderlyingRow {
  ins_code: string;
  symbol: string;
  name: string;
  isin: string;
  last_price: number;
  close_price: number;
  yesterday_price: number;
  day_value_toman: number;
  day_volume: number;
  day_trades: number;
  avg_value_toman: number;
  value_ratio: number;
  buy_queue_volume: number;
  sell_queue_volume: number;
  buy_queue_score: number;
  sell_queue_score: number;
  net_flow_toman: number;
  flow_accel_toman_min: number;
  per_capita_ratio: number;
  buyer_power: number;
  individual_buy_share: number;
  call_score: number;
  put_score: number;
  signal: SignalKind;
  /** Plain-Persian evidence lines behind the signal. */
  reasons: string[];
  option_count: number;
  options_day_value_toman: number;
}

export interface OptionRow {
  ins_code: string;
  symbol: string;
  isin: string;
  kind: "call" | "put" | string;
  underlying_symbol: string;
  ua_ins_code: string;
  strike: number;
  premium_last: number;
  premium_close: number;
  days_to_expiry: number;
  day_value_toman: number;
  day_volume: number;
  day_trades: number;
  break_even: number;
  dist_to_be_pct: number;
  moneyness: string;
  open_interest: number;
}

export interface StatusEvent {
  state: ConnState;
  last_update_ms: number;
  last_update_fa: string;
  market_open: boolean;
  universe_size: number;
  consecutive_failures: number;
}

export interface RadarUpdate {
  underlyings: UnderlyingRow[];
  options: OptionRow[];
  status: StatusEvent;
}
