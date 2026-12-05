//! Signal engine: queue rotation, money-flow injection and intraday momentum → Call/Put scores.
//!
//! All formulas documented inline; every intermediate is derived from verified TSETMC fields.

use crate::config::{FlowSide, PriceBasis};
use crate::db::{DailyRow, SnapRow};
use serde_json::Value;

/// Helpers to read numeric JSON values that may arrive as number/string/null.
pub fn num(v: Option<&serde_json::Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

/// Score in 0..100 for "weakening buy queue / strengthening sell-side pressure" (Put hunting inputs).
fn queue_rotation_score(
    buy_queue_now: f64,
    sell_queue_now: f64,
    buy_queue_hist: &[f64],
    sell_queue_hist: &[f64],
) -> (f64, f64) {
    // Average queue volumes over stored snapshots (minutes-scale persistence).
    let avg_buy = buy_queue_hist.iter().sum::<f64>() / buy_queue_hist.len().max(1) as f64;
    let avg_sell = sell_queue_hist.iter().sum::<f64>() / sell_queue_hist.len().max(1) as f64;

    // Buy-queue drain ratio: how much of the average buy queue has evaporated (0..∞).
    let drain = if avg_buy > 0.0 { (avg_buy - buy_queue_now) / avg_buy } else { 0.0 };
    // Sell-queue build ratio: growth of sell queue vs its average.
    let build = if avg_sell > 0.0 { sell_queue_now / avg_sell } else { 0.0 };

    // Bullish evidence: buy queue exists AND sell queue drained (صف خرید پرقدرت، صف فروش تخلیه‌شده).
    let bullish = 60.0 * clamp01(buy_queue_now / (avg_buy.max(1.0))) * (1.0 - clamp01(drain).min(1.0))
        + 40.0 * clamp01(1.0 - build.min(1.0));
    // Bearish evidence: sell queue exists AND buy queue drained.
    let bearish = 60.0 * clamp01(build.max(0.0)) * clamp01(sell_queue_now / (avg_sell.max(1.0)))
        + 40.0 * clamp01(drain.max(0.0));

    (bullish.clamp(0.0, 100.0), bearish.clamp(0.0, 100.0))
}

fn clamp01(x: f64) -> f64 {
    x.clamp(0.0, 1.0)
}

/// Money-flow inputs for one instrument.
pub struct FlowInput {
    /// Persona-specific net flow today, Toman.
    pub net_flow_toman: f64,
    /// Traded value today, Toman.
    pub day_value_toman: f64,
    /// Average daily value over `avg_days`, Toman.
    pub avg_value_toman: f64,
    /// Flow velocity inside the momentum window, Toman/min.
    pub flow_accel: f64,
    /// سرانه خریدار حقیقی ÷ سرانه فروشنده حقیقی.
    pub per_capita_ratio: f64,
    /// قدرت خریدار حقیقی (buy value/sell value, individual).
    pub buyer_power: f64,
}

/// Queue inputs for one instrument.
pub struct QueueInput {
    pub buy_queue_volume: f64,
    pub sell_queue_volume: f64,
    pub buy_queue_hist: Vec<f64>,
    pub sell_queue_hist: Vec<f64>,
}

/// Combined signal verdict for one underlying.
pub struct Verdict {
    pub call_score: f64,
    pub put_score: f64,
}

/// Weighted fusion of the blueprint's three pillars.
///
/// Call score = queue drain+flip (40%) + flow injection vs history (35%) + per-capita/buyer power (25%)
/// Put score  = queue build+flip (40%) + outflow/sell pressure (35%) + weakening buyers (25%)
pub fn verdict(flow: &FlowInput, queue: &QueueInput) -> Verdict {
    let (q_bull, q_bear) = queue_rotation_score(
        queue.buy_queue_volume,
        queue.sell_queue_volume,
        &queue.buy_queue_hist,
        &queue.sell_queue_hist,
    );

    // Flow vs history: value_ratio = today / average; jump coefficient for volume momentum.
    let value_ratio = if flow.avg_value_toman > 0.0 {
        flow.day_value_toman / flow.avg_value_toman
    } else {
        1.0
    };
    // Flow direction component: normalized net flow relative to day value (−1..1).
    let flow_dir = if flow.day_value_toman > 0.0 {
        (flow.net_flow_toman / flow.day_value_toman).clamp(-1.0, 1.0)
    } else {
        0.0
    };
    // Intraday acceleration: positive and large accel amplifies the direction.
    let accel_amp = (flow.flow_accel.abs() / 1.0e8).clamp(0.0, 1.0); // 100M Toman/min saturates

    let flow_bull = 100.0 * clamp01(value_ratio / 3.0) * (0.5 + 0.5 * (flow_dir.max(0.0) + accel_amp).min(1.0));
    let flow_bear = 100.0 * clamp01(value_ratio / 3.0) * (0.5 + 0.5 * ((-flow_dir).max(0.0) + accel_amp).min(1.0));

    // Per-capita & buyer power (سرانه و قدرت): ratio>1 favors buyers.
    let cap_bull = 100.0 * clamp01((flow.per_capita_ratio - 0.8) / 1.2);
    let pow_bull = 100.0 * clamp01((flow.buyer_power - 0.8) / 1.2);

    let call = 0.40 * q_bull + 0.35 * flow_bull + 0.25 * ((cap_bull + pow_bull) / 2.0);
    let put = 0.40 * q_bear + 0.35 * flow_bear + 0.25 * ((100.0 - cap_bull) / 2.0 + (100.0 - pow_bull) / 2.0);

    Verdict {
        call_score: call.clamp(0.0, 100.0),
        put_score: put.clamp(0.0, 100.0),
    }
}

/// Intraday momentum (شتاب): slope of cumulative-value growth per minute inside the window.
pub fn momentum(snapshots: &[SnapRow], window_min: u32) -> f64 {
    if snapshots.len() < 2 {
        return 0.0;
    }
    let now_ms = snapshots.last().unwrap().ts_ms;
    let since_ms = now_ms - (window_min as i64) * 60_000;
    let in_window: Vec<&SnapRow> = snapshots.iter().filter(|s| s.ts_ms >= since_ms).collect();
    if in_window.len() < 2 {
        return 0.0;
    }
    let first = in_window.first().unwrap();
    let last = in_window.last().unwrap();
    let minutes = ((last.ts_ms - first.ts_ms) as f64 / 60_000.0).max(1.0);
    // Value added per minute inside the window (Toman/min).
    (last.day_value_toman - first.day_value_toman) / minutes
}

/// Average daily value over the history rows (Toman/day), excluding today.
pub fn avg_daily_value(history: &[DailyRow], avg_days: u32) -> f64 {
    // history is newest-first; skip today (first row when it matches today) and take avg_days rows.
    let skip = usize::from(history.first().map(|r| r.d_even == today_deven()).unwrap_or(false));
    let rows: Vec<&DailyRow> = history
        .iter()
        .skip(skip)
        .take(avg_days as usize)
        .collect();
    if rows.is_empty() {
        return 0.0;
    }
    rows.iter().map(|r| r.day_value_toman).sum::<f64>() / rows.len() as f64
}

/// Persona-specific per-capita ratio and buyer power from today's flow.
pub fn persona_metrics(
    ind_buy_value: f64,
    ind_sell_value: f64,
    ind_buy_vol: f64,
    ind_sell_vol: f64,
    ind_buy_count: f64,
    ind_sell_count: f64,
) -> (f64, f64) {
    // سرانه خریدار حقیقی = حجم خرید حقیقی / تعداد خریداران
    let per_capita_buy = if ind_buy_count > 0.0 { ind_buy_vol / ind_buy_count } else { 0.0 };
    let per_capita_sell = if ind_sell_count > 0.0 { ind_sell_vol / ind_sell_count } else { 0.0 };
    let per_capita_ratio = if per_capita_sell > 0.0 { per_capita_buy / per_capita_sell } else { 0.0 };
    // قدرت خریدار حقیقی = ارزش خرید حقیقی / ارزش فروش حقیقی
    let buyer_power = if ind_sell_value > 0.0 { ind_buy_value / ind_sell_value } else { 0.0 };
    (per_capita_ratio, buyer_power)
}

/// Net money flow (Toman) for the chosen persona from today's client-type values.
pub fn persona_net_flow(
    ind_buy_value: f64,
    ind_sell_value: f64,
    leg_buy_value: f64,
    leg_sell_value: f64,
    side: FlowSide,
) -> f64 {
    match side {
        FlowSide::Individual => ind_buy_value - ind_sell_value,
        FlowSide::Legal => leg_buy_value - leg_sell_value,
        FlowSide::Combined => (ind_buy_value + leg_buy_value) - (ind_sell_value + leg_sell_value),
    }
}

/// Break-even and distance-to-BE for a contract.
pub fn break_even(kind: &str, strike: f64, premium: f64) -> f64 {
    if kind == "call" {
        strike + premium
    } else {
        (strike - premium).max(0.0)
    }
}

/// Distance from basis price to break-even, percent (positive when basis is above BE → in profit zone for call buyers).
pub fn dist_to_be_pct(basis: PriceBasis, kind: &str, strike: f64, premium: f64, last: f64, close: f64) -> f64 {
    let be = break_even(kind, strike, premium);
    let ref_price = match basis {
        PriceBasis::Last => last,
        PriceBasis::Close => close,
    };
    if be > 0.0 && ref_price > 0.0 {
        (ref_price - be) / be * 100.0
    } else {
        0.0
    }
}

/// Moneyness of a contract vs the basis price.
pub fn moneyness(kind: &str, strike: f64, ref_price: f64) -> &'static str {
    if ref_price <= 0.0 {
        return "—";
    }
    let diff = ref_price - strike;
    match kind {
        "call" => {
            if diff.abs() <= strike * 0.01 { "ATM" }
            else if diff > 0.0 { "ITM" }
            else { "OTM" }
        }
        _ => {
            if diff.abs() <= strike * 0.01 { "ATM" }
            else if diff < 0.0 { "ITM" }
            else { "OTM" }
        }
    }
}

fn today_deven() -> i64 {
    let now = chrono::Local::now();
    now.format("%Y%m%d").to_string().parse().unwrap_or(0)
}

/// Signal label from the two scores with the user's thresholds.
pub fn signal_label(call_score: f64, put_score: f64) -> crate::dto::SignalKind {
    use crate::dto::SignalKind::*;
    let strong = 70.0;
    let mild = 55.0;
    // buyer filters gate bullish labels (blueprint: آستانه‌های سرانه و قدرت)
    let bullish_ok = call_score >= put_score;
    if bullish_ok && call_score >= strong {
        CallStrong
    } else if bullish_ok && call_score >= mild {
        Call
    } else if !bullish_ok && put_score >= strong {
        PutStrong
    } else if !bullish_ok && put_score >= mild {
        Put
    } else {
        Neutral
    }
    // note: per-capita/buyer-power thresholds are applied upstream as row filters
}

/// Persian digit conversion for evidence lines (خوانایی اعداد فارسی در UI).
/// Large values keep 0 decimals; small ratios keep 2 ("۲.۱۰×") — mirrors the JS faFixed.
fn fa_num(x: f64) -> String {
    let a = x.abs();
    let sign = if x < 0.0 { "−" } else { "" };
    let body = if a >= 1000.0 {
        // Rust has no `,` grouping in format strings — group manually with a thin separator.
        group_thousands(&format!("{:.0}", a))
    } else {
        format!("{:.2}", a)
    };
    let persian: String = body.chars().map(persian_digit).collect();
    format!("{sign}{persian}")
}

fn persian_digit(c: char) -> char {
    match c {
        '0' => '۰',
        '1' => '۱',
        '2' => '۲',
        '3' => '۳',
        '4' => '۴',
        '5' => '۵',
        '6' => '۶',
        '7' => '۷',
        '8' => '۸',
        '9' => '۹',
        _ => c,
    }
}

/// Insert thousands separators into a plain ASCII-digit integer string ("1234567" → "1٬234٬567").
fn group_thousands(s: &str) -> String {
    let digits: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
    let mut out = String::new();
    let n = digits.len();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (n - i) % 3 == 0 {
            out.push('٬');
        }
        out.push(c);
    }
    if out.is_empty() {
        out.push('0');
    }
    out
}

/// Toman → human scale (میلیارد/میلیون تومان) for evidence lines.
fn fa_toman(toman: f64) -> String {
    let a = toman.abs();
    if a >= 1e9 {
        format!("{} میلیارد تومان", fa_num(toman / 1e9))
    } else if a >= 1e6 {
        format!("{} میلیون تومان", fa_num(toman / 1e6))
    } else if a >= 1e3 {
        format!("{} هزار تومان", fa_num(toman / 1e3))
    } else {
        format!("{} تومان", fa_num(toman))
    }
}

/// Persona name in Persian for evidence lines.
fn persona_fa(side: FlowSide) -> &'static str {
    match side {
        FlowSide::Individual => "حقیقی",
        FlowSide::Legal => "حقوقی",
        FlowSide::Combined => "حقیقی+حقوقی",
    }
}

/// Build the plain-language evidence lines behind a row's signal.
/// Only *observed* facts appear: queue state vs its recent average, net money flow
/// vs the daily average, and per-capita / buyer power. No line is emitted when the
/// evidence is flat, so quiet stocks stay quiet.
pub fn reasons(
    buy_q: f64,
    sell_q: f64,
    buy_hist: &[f64],
    sell_hist: &[f64],
    net_flow: f64,
    day_value: f64,
    avg_value: f64,
    per_capita: f64,
    buyer_power: f64,
    side: FlowSide,
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let persona = persona_fa(side);

    // ── Queue evidence (صف خرید/فروش) ─────────────────────────────
    let avg_buy = buy_hist.iter().sum::<f64>() / buy_hist.len().max(1) as f64;
    let avg_sell = sell_hist.iter().sum::<f64>() / sell_hist.len().max(1) as f64;

    if buy_q > 0.0 {
        // Buy queue present: how does it compare with its recent average?
        if avg_buy > 0.0 && buy_q < avg_buy * 0.7 {
            out.push(format!(
                "صف خرید {} سهم — در حال جمع‌شدن: از میانگین اخیر ({}) پایین‌تر آمده",
                fa_num(buy_q),
                fa_num(avg_buy)
            ));
        } else if avg_buy > 0.0 && buy_q > avg_buy * 1.3 {
            out.push(format!(
                "صف خرید {} سهم — در حال تقویت: از میانگین اخیر ({}) بالاتر رفته",
                fa_num(buy_q),
                fa_num(avg_buy)
            ));
        } else if avg_buy <= 0.0 {
            out.push(format!("صف خرید تازه تشکیل شده: {} سهم در صف خرید", fa_num(buy_q)));
        }
    }
    if sell_q > 0.0 {
        if avg_sell > 0.0 && sell_q > avg_sell * 1.3 {
            out.push(format!(
                "صف فروش {} سهم — در حال سنگین‌شدن: از میانگین اخیر ({}) بالاتر رفته",
                fa_num(sell_q),
                fa_num(avg_sell)
            ));
        } else if avg_sell <= 0.0 {
            out.push(format!("صف فروش تازه تشکیل شده: {} سهم در صف فروش", fa_num(sell_q)));
        }
    }
    if buy_q <= 0.0 && sell_q <= 0.0 && !buy_hist.is_empty() {
        // There WAS a queue earlier but it's gone now — ask side cleared.
        if avg_buy > 0.0 {
            out.push(format!(
                "صف خرید تخلیه شد (میانگین اخیر {}) — تقاضا مصرف/پر شد",
                fa_num(avg_buy)
            ));
        }
        if avg_sell > 0.0 {
            out.push(format!(
                "صف فروش تخلیه شد (میانگین اخیر {}) — فشار عرضه جذب شد",
                fa_num(avg_sell)
            ));
        }
    }

    // ── Money-flow evidence (جریان پول) ───────────────────────────
    if net_flow.abs() >= 1e9 {
        // significant: ≥ 1 میلیارد تومان
        let dir = if net_flow > 0.0 { "ورود" } else { "خروج" };
        out.push(format!(
            "{} {} ({})",
            dir,
            persona,
            fa_toman(net_flow)
        ));
        if avg_value > 0.0 && day_value > avg_value * 2.0 {
            out.push(format!(
                "ارزش معاملات امروز {} برابر میانگین روزانه — پول هوشمند فعال",
                fa_num(day_value / avg_value)
            ));
        }
    }

    // ── Persona quality (سرانه و قدرت) ────────────────────────────
    if per_capita >= 1.5 && buyer_power >= 1.5 {
        out.push(format!(
            "سرانه خریدار {}× فروشنده و قدرت خریدار {}× — خریداران حقیقی سنگین‌تر",
            fa_num(per_capita),
            fa_num(buyer_power)
        ));
    } else if per_capita > 0.0 && per_capita <= 0.67 {
        out.push(format!(
            "سرانه فروشنده {}× خریدار — فروشندگان حقیقی قوی‌تر",
            fa_num(1.0 / per_capita.max(1e-9))
        ));
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fa_num_groups_and_persianizes() {
        assert_eq!(fa_num(1_234_567.0), "۱٬۲۳۴٬۵۶۷");
        assert_eq!(fa_num(2.1), "۲.۱۰");
        assert_eq!(fa_num(0.0), "۰.۰۰");
    }

    #[test]
    fn fa_num_keeps_decimal_for_billions() {
        // 2.5B must render as "۲.۵۰", not "۳" — regression: old code rounded it.
        assert_eq!(fa_num(2.5), "۲.۵۰");
        assert_eq!(fa_num(2.5e9 / 1e9), "۲.۵۰");
    }

    #[test]
    fn reasons_buy_queue_building() {
        let r = reasons(
            1_500_000.0, 0.0, &[1_000_000.0, 1_000_000.0], &[], 2.5e9, 2e10, 1e10, 1.8, 1.9,
            FlowSide::Individual,
        );
        assert!(r.iter().any(|x| x.contains("در حال تقویت")));
        assert!(r.iter().any(|x| x.contains("ورود حقیقی")));
        assert!(r.iter().any(|x| x.contains("۲.۵۰ میلیارد تومان")));
        assert!(r.iter().any(|x| x.contains("سرانه خریدار")));
    }

    #[test]
    fn reasons_buy_queue_draining() {
        let r = reasons(
            500_000.0, 0.0, &[1_000_000.0, 1_000_000.0], &[], 0.0, 1e10, 1e10, 1.0, 1.0,
            FlowSide::Individual,
        );
        assert!(r.iter().any(|x| x.contains("در حال جمع‌شدن")));
    }

    #[test]
    fn reasons_sell_queue_heavy() {
        let r = reasons(
            0.0, 2_200_000.0, &[], &[1_000_000.0, 1_000_000.0], -2.5e9, 1e10, 1e10, 0.5, 0.6,
            FlowSide::Individual,
        );
        assert!(r.iter().any(|x| x.contains("در حال سنگین‌شدن")));
        assert!(r.iter().any(|x| x.contains("خروج حقیقی")));
        assert!(r.iter().any(|x| x.contains("سرانه فروشنده")));
    }

    #[test]
    fn reasons_quiet_stock_stays_quiet() {
        let r = reasons(0.0, 0.0, &[], &[], 0.0, 1e10, 1e10, 1.0, 1.0, FlowSide::Individual);
        assert!(r.is_empty());
    }

    #[test]
    fn reasons_flow_decimal_survives() {
        // 2.5e9 → "۲.۵۰ میلیارد تومان" (decimal preserved end-to-end).
        let r = reasons(0.0, 0.0, &[], &[], 2.5e9, 2e10, 1e10, 1.0, 1.0, FlowSide::Combined);
        assert!(r.iter().any(|x| x.contains("۲.۵۰ میلیارد تومان")), "{r:?}");
    }
}
