//! DTOs shared between the Rust backend and the TypeScript frontend (single source of truth).

use serde::{Deserialize, Serialize};

/// Connection state reported to the UI status bar (Persian labels live in the frontend).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ConnState {
    /// Market data flowing.
    Online,
    /// Network down / API unreachable; last known data still shown.
    Offline,
    /// Retrying after failures (with attempts count in the payload).
    Degraded,
    /// Market closed (outside trading hours) — polling idle but alive.
    MarketClosed,
}

/// One live snapshot of an optioned underlying stock (row of the base-stocks table).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnderlyingRow {
    /// Instrument code (insCode) of the underlying.
    pub ins_code: String,
    /// Short symbol (lVal18AFC), normalized Persian digits as-is.
    pub symbol: String,
    /// Full name (lVal30).
    pub name: String,
    /// ISIN code (cIsin) — used to build the Mofid technical-chart deep link.
    pub isin: String,
    /// آخرین قیمت
    pub last_price: f64,
    /// قیمت پایانی
    pub close_price: f64,
    /// دیروز
    pub yesterday_price: f64,
    /// Value traded today in Toman.
    pub day_value_toman: f64,
    /// Volume traded today (shares).
    pub day_volume: f64,
    /// Trades count today.
    pub day_trades: f64,
    /// Average daily value over `avg_days` trading days, Toman.
    pub avg_value_toman: f64,
    /// day value / avg value.
    pub value_ratio: f64,
    /// Buy queue volume (level-1 bid qty), 0 when none.
    pub buy_queue_volume: f64,
    /// Sell queue volume (level-1 ask qty), 0 when none.
    pub sell_queue_volume: f64,
    /// Buy queue minutes-old score (how long the queue persisted), heuristic.
    pub buy_queue_score: f64,
    /// Sell queue minutes-old score.
    pub sell_queue_score: f64,
    /// Net money-flow today for the chosen persona, Toman (+ inflow / − outflow).
    pub net_flow_toman: f64,
    /// Intraday flow acceleration inside the momentum window, Toman per minute.
    pub flow_accel_toman_min: f64,
    /// سرانه خریدار حقیقی / فروشنده حقیقی (per-capita ratio, >1 means stronger buyers).
    pub per_capita_ratio: f64,
    /// قدرت خریدار حقیقی (buyer power, >1 buyer dominant).
    pub buyer_power: f64,
    /// Individual buy volume share of total today (0..1).
    pub individual_buy_share: f64,
    /// Bullish signal score 0..100 (Call hunting).
    pub call_score: f64,
    /// Bearish signal score 0..100 (Put hunting).
    pub put_score: f64,
    /// Signal label derived from scores.
    pub signal: SignalKind,
    /// Human-readable evidence lines behind the signal (queue + flow + persona).
    pub reasons: Vec<String>,
    /// Number of active option contracts on this underlying.
    pub option_count: u32,
    /// Daily value of ALL option contracts on this underlying, Toman.
    pub options_day_value_toman: f64,
}

/// Signal label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignalKind {
    /// Strong bullish (queue drain + inflow + momentum all firing).
    CallStrong,
    /// Moderate bullish.
    Call,
    /// Strong bearish.
    PutStrong,
    /// Moderate bearish.
    Put,
    /// Nothing decisive.
    Neutral,
}

/// One option contract row (Call or Put leg of the chain).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OptionRow {
    /// Option instrument code.
    pub ins_code: String,
    /// Option symbol (lVal18AFC_C/_P).
    pub symbol: String,
    /// ISIN of the option contract (for the Mofid chart deep link).
    pub isin: String,
    /// "call" | "put".
    pub kind: String,
    /// Underlying symbol.
    pub underlying_symbol: String,
    /// Underlying insCode (for grouping).
    pub ua_ins_code: String,
    /// Strike price, Rial.
    pub strike: f64,
    /// Option last price (premium), Rial.
    pub premium_last: f64,
    /// Option closing (VWAP) price, Rial.
    pub premium_close: f64,
    /// Days remaining to expiry.
    pub days_to_expiry: i64,
    /// Traded value today, Toman.
    pub day_value_toman: f64,
    /// Traded volume today (contracts).
    pub day_volume: f64,
    /// Trades count today.
    pub day_trades: f64,
    /// Break-even price of the underlying, Rial: strike + premium (call) / strike − premium (put).
    pub break_even: f64,
    /// Distance from the selected basis price to break-even, percent (positive = above BE).
    pub dist_to_be_pct: f64,
    /// Moneyness vs the selected basis: ITM / ATM / OTM.
    pub moneyness: String,
    /// Open interest (contracts).
    pub open_interest: f64,
}

/// Status payload pushed to the UI on every refresh cycle.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatusEvent {
    pub state: ConnState,
    /// Unix ms of the last successful update.
    pub last_update_ms: i64,
    /// Persian-formatted clock string of the last update (built in Rust with chrono).
    pub last_update_fa: String,
    /// Market open? (deduced from time-of-day and Iran holidays ignored).
    pub market_open: bool,
    /// Number of underlyings in the current universe.
    pub universe_size: u32,
    /// Consecutive failures counter (0 when healthy).
    pub consecutive_failures: u32,
}

/// Payload pushed when new tables data is ready.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RadarUpdate {
    pub underlyings: Vec<UnderlyingRow>,
    pub options: Vec<OptionRow>,
    pub status: StatusEvent,
}
