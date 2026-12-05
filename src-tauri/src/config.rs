//! User-editable settings + thresholds (all fields are surfaced in the UI settings panel).

use serde::{Deserialize, Serialize};

/// Money-flow persona selector: individual (حقیقی), legal (حقوقی) or combined.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FlowSide {
    /// حقیقی
    Individual,
    /// حقوقی
    Legal,
    /// ترکیبی
    Combined,
}

impl Default for FlowSide {
    fn default() -> Self {
        FlowSide::Combined
    }
}

/// Break-even reference price for the underlying.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PriceBasis {
    /// آخرین قیمت
    Last,
    /// قیمت پایانی
    Close,
}

impl Default for PriceBasis {
    fn default() -> Self {
        PriceBasis::Close
    }
}

/// Contract side filter: both / call only / put only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SideFilter {
    All,
    Call,
    Put,
}

impl Default for SideFilter {
    fn default() -> Self {
        SideFilter::All
    }
}

/// Radar polling cadence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RefreshRate {
    Sec15,
    Sec30,
    Sec60,
    Sec120,
}

impl Default for RefreshRate {
    fn default() -> Self {
        RefreshRate::Sec30
    }
}

impl RefreshRate {
    pub fn as_secs(self) -> u64 {
        match self {
            RefreshRate::Sec15 => 15,
            RefreshRate::Sec30 => 30,
            RefreshRate::Sec60 => 60,
            RefreshRate::Sec120 => 120,
        }
    }
}

/// All knob values chosen by the user; defaults follow the blueprint.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Historical averaging window in trading days (blueprint default: 20).
    pub avg_days: u32,
    /// Intraday acceleration window in minutes (blueprint default: 15).
    pub momentum_window_min: u32,
    /// Money-flow persona.
    pub flow_side: FlowSide,
    /// Minimum daily traded value of an option contract, in Toman (default 1e9 = ۱ میلیارد تومان).
    pub min_option_value_toman: f64,
    /// Contract side filter.
    pub side_filter: SideFilter,
    /// Break-even reference price.
    pub price_basis: PriceBasis,
    /// Radar polling cadence.
    pub refresh_secs: RefreshRate,
    /// Minimum individual buy/sell per-capita ratio (سرانه خریدار حقیقی به فروشنده حقیقی).
    pub min_per_capita_ratio: f64,
    /// Minimum buyer power ratio (قدرت خریدار حقیقی).
    pub min_buyer_power: f64,
    /// Minimum volume jump coefficient vs the historical average (ضریب جهش حجم).
    pub min_volume_jump: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            avg_days: 20,
            momentum_window_min: 15,
            flow_side: FlowSide::Combined,
            min_option_value_toman: 1.0e9,
            side_filter: SideFilter::All,
            price_basis: PriceBasis::Close,
            refresh_secs: RefreshRate::Sec30,
            min_per_capita_ratio: 1.0,
            min_buyer_power: 1.0,
            min_volume_jump: 2.0,
        }
    }
}

impl Settings {
    /// Clamp values into sane ranges after deserialization (blueprint: 5..60 days, 5/15/30/60 min).
    pub fn sanitized(mut self) -> Self {
        self.avg_days = self.avg_days.clamp(5, 60);
        let allowed_momentum = [5u32, 15, 30, 60];
        if !allowed_momentum.contains(&self.momentum_window_min) {
            self.momentum_window_min = 15;
        }
        self.min_option_value_toman = self.min_option_value_toman.max(0.0);
        self.min_per_capita_ratio = self.min_per_capita_ratio.max(0.0);
        self.min_buyer_power = self.min_buyer_power.max(0.0);
        self.min_volume_jump = self.min_volume_jump.max(0.0);
        self
    }
}
