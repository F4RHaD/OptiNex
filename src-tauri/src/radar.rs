//! The radar loop: fetch chain → discover underlyings → per-instrument detail → signals → RadarUpdate.

use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;
use tauri::AppHandle;

use crate::api::{ApiError, TsetmcClient};
use crate::config::{PriceBasis, Settings, SideFilter};
use crate::db::{DailyRow, Db, SnapRow};
use crate::dto::{ConnState, OptionRow, RadarUpdate, StatusEvent, UnderlyingRow};
use crate::engine;

/// Rial → Toman divisor (TSETMC values are in Rial).
pub const RIAL_PER_TOMAN: f64 = 10.0;

pub struct Radar {
    pub client: TsetmcClient,
    pub db: std::sync::Arc<Db>,
}

pub struct UnderlyingAgg {
    ua_code: String,
    ua_name_str: String,
    ua_symbol: String,
    ua_isin: String,
    last: f64,
    close: f64,
    yesterday: f64,
    options: Vec<OptionRow>,
    option_value_rial: f64,
}

impl Radar {
    /// One full refresh cycle. Returns the computed tables (caller stores + emits).
    pub async fn cycle(&self, _app: &AppHandle, settings: &Settings) -> Result<RadarUpdate, ApiError> {
        let now_ms = now_ms();

        // 1) Option chain — the single source of the underlyings universe (سهم‌های آپشن‌دار).
        let chain = self
            .client
            .get_envelope("/Instrument/GetInstrumentOptionMarketWatch/0", "instrumentOptMarketWatch")
            .await?;
        let rows = chain.as_array().cloned().unwrap_or_default();

        // 2) Group by underlying; collect per-underlying aggregates + option legs.
        let mut universe: HashMap<String, UnderlyingAgg> = HashMap::new();
        for row in rows.iter() {
            let ua_code = row.get("uaInsCode").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if ua_code.is_empty() {
                continue;
            }
            let agg = universe.entry(ua_code.clone()).or_insert_with(|| UnderlyingAgg {
                ua_code: ua_code.clone(),
                ua_name_str: row
                    .get("lval30_UA")
                    .or_else(|| row.get("lVal30_UA"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                ua_symbol: String::new(),
                ua_isin: String::new(),
                last: 0.0,
                close: 0.0,
                yesterday: 0.0,
                options: Vec::new(),
                option_value_rial: 0.0,
            });
            agg.close = engine::num(row.get("pClosing_UA"));
            agg.last = engine::num(row.get("pDrCotVal_UA"));
            agg.yesterday = engine::num(row.get("priceYesterday_UA"));

            for side in ["C", "P"] {
                let symbol = row.get(format!("lVal18AFC_{side}")).and_then(|v| v.as_str()).unwrap_or("").to_string();
                let ins_code = row.get(format!("insCode_{side}")).and_then(|v| v.as_str()).unwrap_or("").to_string();
                if symbol.is_empty() || ins_code.is_empty() {
                    continue;
                }
                let volume = engine::num(row.get(&format!("qTotTran5J_{side}")));
                let trades = engine::num(row.get(&format!("zTotTran_{side}")));
                let value_rial = engine::num(row.get(&format!("qTotCap_{side}")));
                let premium_last = engine::num(row.get(&format!("pDrCotVal_{side}")));
                let premium_close = engine::num(row.get(&format!("pClosing_{side}")));
                let oip = engine::num(row.get(&format!("oP_{side}")));
                let strike = engine::num(row.get("strikePrice"));
                let dte = row.get("remainedDay").and_then(|v| v.as_i64()).unwrap_or(0);
                let kind = if side == "C" { "call" } else { "put" };
                // Option ISIN (for the Mofid chart deep link); chain may expose it per side,
                // fall back to empty and let the frontend link the underlying chart instead.
                let opt_isin = row
                    .get(format!("isinCode_{side}"))
                    .or_else(|| row.get(format!("cIsin_{side}")))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();

                agg.option_value_rial += value_rial;
                agg.options.push(OptionRow {
                    ins_code,
                    symbol,
                    isin: opt_isin,
                    kind: kind.to_string(),
                    underlying_symbol: agg.ua_name_str.clone(),
                    ua_ins_code: agg.ua_code.clone(),
                    strike,
                    premium_last,
                    premium_close,
                    days_to_expiry: dte,
                    day_value_toman: value_rial / RIAL_PER_TOMAN,
                    day_volume: volume,
                    day_trades: trades,
                    break_even: engine::break_even(kind, strike, premium_last.max(premium_close)),
                    dist_to_be_pct: 0.0,
                    moneyness: String::new(),
                    open_interest: oip,
                });
            }
        }

        // 3) Per-underlying detail (rate-limited by the client): flow, queues, last info, history.
        let mut underlying_rows: Vec<UnderlyingRow> = Vec::with_capacity(universe.len());
        let mut option_rows: Vec<OptionRow> = Vec::new();

        for (_ua_code, agg) in universe.iter_mut() {
            let ua_code = agg.ua_code.clone();

            let flow_today = self
                .client
                .get_envelope(&format!("/ClientType/GetClientType/{ua_code}/1/0"), "clientType")
                .await;
            let info = self
                .client
                .get_envelope(&format!("/ClosingPrice/GetClosingPriceInfo/{ua_code}"), "closingPriceInfo")
                .await;
            let limits = self
                .client
                .get_envelope(&format!("/BestLimits/{ua_code}"), "bestLimits")
                .await;
            let ident = self
                .client
                .get_envelope(&format!("/Instrument/GetInstrumentInfo/{ua_code}"), "instrumentInfo")
                .await;
            if let Ok(v) = &ident {
                agg.ua_symbol = v.get("lVal18AFC").and_then(|x| x.as_str()).unwrap_or("").to_string();
                agg.ua_isin = v.get("cIsin").and_then(|x| x.as_str()).unwrap_or("").to_string();
            }

            // Daily history (cached per day in SQLite).
            let history = self.ensure_history(&ua_code).await;
            let avg_value = engine::avg_daily_value(&history, settings.avg_days);

            let (ind_b_v, ind_b_cnt, ind_s_v, ind_s_cnt) = match &flow_today {
                Ok(v) => (
                    engine::num(v.get("buy_I_Volume")),
                    engine::num(v.get("buy_I_Count").or(v.get("buy_CountI"))),
                    engine::num(v.get("sell_I_Volume")),
                    engine::num(v.get("sell_I_Count").or(v.get("sell_CountI"))),
                ),
                Err(_) => (0.0, 0.0, 0.0, 0.0),
            };

            let (day_value_rial, day_volume, day_trades) = match &info {
                Ok(v) => (
                    engine::num(v.get("qTotCap")),
                    engine::num(v.get("qTotTran5J")),
                    engine::num(v.get("zTotTran")),
                ),
                Err(_) => (0.0, 0.0, 0.0),
            };

            let (buy_q, sell_q) = match &limits {
                Ok(v) => v.as_array().map(|arr| {
                    let first = arr.first().cloned().unwrap_or(Value::Null);
                    (engine::num(first.get("qTitMeDem")), engine::num(first.get("qTitMeOf")))
                }).unwrap_or((0.0, 0.0)),
                Err(_) => (0.0, 0.0),
            };

            // Persona flow from today's cached history row (values are published there).
            let hist_today = history.first().filter(|r| r.d_even == today_deven());
            let ind_buy_value = hist_today.map(|r| r.ind_buy_value).unwrap_or(0.0);
            let ind_sell_value = hist_today.map(|r| r.ind_sell_value).unwrap_or(0.0);
            let leg_buy_value = hist_today.map(|r| r.leg_buy_value).unwrap_or(0.0);
            let leg_sell_value = hist_today.map(|r| r.leg_sell_value).unwrap_or(0.0);

            let net_flow = engine::persona_net_flow(
                ind_buy_value,
                ind_sell_value,
                leg_buy_value,
                leg_sell_value,
                settings.flow_side,
            );

            // Snapshot persist + momentum over the stored window.
            let day_value_toman = day_value_rial / RIAL_PER_TOMAN;
            let _ = self.db.insert_snapshots(&[SnapRow {
                ins_code: ua_code.clone(),
                ts_ms: now_ms,
                last_price: agg.last,
                close_price: agg.close,
                day_value_toman,
                day_volume,
                buy_queue_volume: buy_q,
                sell_queue_volume: sell_q,
                net_flow_toman: net_flow,
            }]);
            let snaps = self
                .db
                .snapshots_since(&ua_code, now_ms - (settings.momentum_window_min as i64 + 5) * 60_000)
                .unwrap_or_default();
            let flow_accel = engine::momentum(&snaps, settings.momentum_window_min);

            let (per_capita, buyer_power) = engine::persona_metrics(
                ind_buy_value,
                ind_sell_value,
                hist_today.map(|r| r.ind_buy_volume).unwrap_or(ind_b_v),
                hist_today.map(|r| r.ind_sell_volume).unwrap_or(ind_s_v),
                ind_b_cnt,
                ind_s_cnt,
            );

            let buy_hist: Vec<f64> = snaps.iter().map(|s| s.buy_queue_volume).collect();
            let sell_hist: Vec<f64> = snaps.iter().map(|s| s.sell_queue_volume).collect();

            // Evidence lines built before the verdict consumes the history vectors (move order).
            let reasons = engine::reasons(
                buy_q,
                sell_q,
                &buy_hist,
                &sell_hist,
                net_flow,
                day_value_toman,
                avg_value,
                per_capita,
                buyer_power,
                settings.flow_side,
            );

            let verdict = engine::verdict(
                &engine::FlowInput {
                    net_flow_toman: net_flow,
                    day_value_toman,
                    avg_value_toman: avg_value,
                    flow_accel,
                    per_capita_ratio: per_capita,
                    buyer_power,
                },
                &engine::QueueInput {
                    buy_queue_volume: buy_q,
                    sell_queue_volume: sell_q,
                    buy_queue_hist: buy_hist,
                    sell_queue_hist: sell_hist,
                },
            );

            let individual_buy_share = if (ind_b_v + ind_s_v) > 0.0 {
                ind_b_v / (ind_b_v + ind_s_v)
            } else {
                0.0
            };

            underlying_rows.push(UnderlyingRow {
                ins_code: ua_code.clone(),
                symbol: agg.ua_symbol.clone(),
                name: agg.ua_name_str.clone(),
                isin: agg.ua_isin.clone(),
                last_price: agg.last,
                close_price: agg.close,
                yesterday_price: agg.yesterday,
                day_value_toman,
                day_volume,
                day_trades,
                avg_value_toman: avg_value,
                value_ratio: if avg_value > 0.0 { day_value_toman / avg_value } else { 0.0 },
                buy_queue_volume: buy_q,
                sell_queue_volume: sell_q,
                buy_queue_score: 0.0,
                sell_queue_score: 0.0,
                net_flow_toman: net_flow,
                flow_accel_toman_min: flow_accel,
                per_capita_ratio: per_capita,
                buyer_power,
                individual_buy_share,
                call_score: verdict.call_score,
                put_score: verdict.put_score,
                signal: engine::signal_label(verdict.call_score, verdict.put_score),
                reasons,
                option_count: agg.options.len() as u32,
                options_day_value_toman: agg.option_value_rial / RIAL_PER_TOMAN,
            });

            // Option rows with basis-dependent fields.
            let ref_price = match settings.price_basis {
                PriceBasis::Last => agg.last,
                PriceBasis::Close => agg.close,
            };
            for mut opt in agg.options.clone() {
                opt.underlying_symbol = agg.ua_symbol.clone();
                opt.dist_to_be_pct = engine::dist_to_be_pct(
                    settings.price_basis,
                    &opt.kind,
                    opt.strike,
                    opt.premium_last.max(opt.premium_close),
                    agg.last,
                    agg.close,
                );
                opt.moneyness = engine::moneyness(&opt.kind, opt.strike, ref_price).to_string();
                option_rows.push(opt);
            }
        }

        // 4) Filters (blueprint §3): side filter + min traded value.
        option_rows.retain(|o| match settings.side_filter {
            SideFilter::All => true,
            SideFilter::Call => o.kind == "call",
            SideFilter::Put => o.kind == "put",
        });
        option_rows.retain(|o| o.day_value_toman >= settings.min_option_value_toman);

        let status = StatusEvent {
            state: ConnState::Online,
            last_update_ms: now_ms,
            last_update_fa: chrono_clock(now_ms),
            market_open: is_market_open(),
            universe_size: underlying_rows.len() as u32,
            consecutive_failures: 0,
        };
        let _ = self.db.save_status(&status);
        Ok(RadarUpdate {
            underlyings: underlying_rows,
            options: option_rows,
            status,
        })
    }

    /// Fetch ClientTypeHistory + daily closing once per day per instrument; cache into SQLite.
    async fn ensure_history(&self, ins_code: &str) -> Vec<DailyRow> {
        let last_deven = self.db.last_daily_deven(ins_code).unwrap_or(0);
        if last_deven < today_deven() {
            if let Ok(hist) = self
                .client
                .get_envelope(&format!("/ClientType/GetClientTypeHistory/{ins_code}"), "clientType")
                .await
            {
                let _ = self.db.upsert_daily(&parse_history(&hist, ins_code));
            }
            if let Ok(daily) = self
                .client
                .get_envelope(
                    &format!("/ClosingPrice/GetClosingPriceDailyList/{ins_code}/60"),
                    "closingPriceDaily",
                )
                .await
            {
                let _ = self.db.upsert_daily(&parse_daily(&daily, ins_code));
            }
        }
        self.db.daily_history(ins_code, 60).unwrap_or_default()
    }
}

fn parse_history(v: &Value, ins_code: &str) -> Vec<DailyRow> {
    let arr = v.as_array().cloned().unwrap_or_default();
    arr.iter()
        .map(|r| DailyRow {
            ins_code: ins_code.to_string(),
            d_even: r.get("recDate").and_then(|x| x.as_i64()).unwrap_or(0),
            close_price: 0.0,
            day_value_toman: 0.0,
            day_volume: 0.0,
            ind_buy_value: engine::num(r.get("buy_I_Value")),
            ind_sell_value: engine::num(r.get("sell_I_Value")),
            leg_buy_value: engine::num(r.get("buy_N_Value")),
            leg_sell_value: engine::num(r.get("sell_N_Value")),
            ind_buy_volume: engine::num(r.get("buy_I_Volume")),
            ind_sell_volume: engine::num(r.get("sell_I_Volume")),
            leg_buy_volume: engine::num(r.get("buy_N_Volume")),
            leg_sell_volume: engine::num(r.get("sell_N_Volume")),
        })
        .collect()
}

fn parse_daily(v: &Value, ins_code: &str) -> Vec<DailyRow> {
    let arr = v.as_array().cloned().unwrap_or_default();
    arr.iter()
        .map(|r| DailyRow {
            ins_code: ins_code.to_string(),
            d_even: r.get("dEven").and_then(|x| x.as_i64()).unwrap_or(0),
            close_price: engine::num(r.get("pClosing")),
            day_value_toman: engine::num(r.get("qTotCap")) / RIAL_PER_TOMAN,
            day_volume: engine::num(r.get("qTotTran5J")),
            ind_buy_value: 0.0,
            ind_sell_value: 0.0,
            leg_buy_value: 0.0,
            leg_sell_value: 0.0,
            ind_buy_volume: 0.0,
            ind_sell_volume: 0.0,
            leg_buy_volume: 0.0,
            leg_sell_volume: 0.0,
        })
        .collect()
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn today_deven() -> i64 {
    chrono::Local::now().format("%Y%m%d").to_string().parse().unwrap_or(0)
}

/// Market hours of TSE: Sat–Wed ~08:45–12:30 local; Thu/Fri closed.
pub fn is_market_open() -> bool {
    use chrono::{Datelike, Local, Timelike};
    let now = Local::now();
    let wd = now.weekday().number_from_monday(); // Thu=4, Fri=5
    if wd == 4 || wd == 5 {
        return false;
    }
    let mins = now.hour() * 60 + now.minute();
    (8 * 60 + 45..=12 * 60 + 30).contains(&mins)
}

/// Clock label of the last update (frontend renders Persian digits).
fn chrono_clock(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|d| d.with_timezone(&chrono::Local).format("%H:%M:%S").to_string())
        .unwrap_or_default()
}
