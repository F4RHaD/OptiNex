// Dev mock: realistic-shaped RadarUpdate so the UI can be eyeballed without TSETMC.
// Enable with ?mock=1 (vite dev or the built page served statically). Data is
// deterministic, only for layout/UX verification — never shown by default.
import type { RadarUpdate, Settings, UnderlyingRow, OptionRow } from "./types";

const now = Date.now();

const u = (
  i: number, symbol: string, name: string, last: number, chgPct: number,
  dayValue: number, ratio: number, buyQ: number, sellQ: number, buyHist: number[],
  sellHist: number[], netFlow: number, pcap: number, power: number, callScore: number,
  putScore: number, signal: UnderlyingRow["signal"], reasons: string[],
): UnderlyingRow => ({
  ins_code: `mock-ua-${i}`,
  symbol, name, isin: `IRR3O0101CRL${i}`,
  last_price: last,
  close_price: last * 0.995,
  yesterday_price: last / (1 + chgPct / 100),
  day_value_toman: dayValue,
  day_volume: dayValue / (last / 10),
  day_trades: 3500 + i * 111,
  avg_value_toman: dayValue / ratio,
  value_ratio: ratio,
  buy_queue_volume: buyQ,
  sell_queue_volume: sellQ,
  buy_queue_score: 40 + i,
  sell_queue_score: 20 + i,
  net_flow_toman: netFlow,
  flow_accel_toman_min: netFlow / 900,
  per_capita_ratio: pcap,
  buyer_power: power,
  individual_buy_share: 0.55 + (i % 5) / 20,
  call_score: callScore,
  put_score: putScore,
  signal,
  reasons,
  option_count: 6,
  options_day_value_toman: 2e9 + i * 3e8,
});

const underlyings: UnderlyingRow[] = [
  u(1, "تایر", "شرکت تولیدی تایر و خودرو آپشن‌دار", 8500, 6.4, 45e9, 3.2, 1_500_000, 0,
    [1_000_000, 1_050_000], [], 2.5e9, 2.1, 1.8, 78, 22, "call_strong",
    ["صف خرید ۱٬۵۰۰٬۰۰۰ سهم — در حال تقویت: از میانگین اخیر (۱٬۰۲۵٬۰۰۰) بالاتر رفته",
     "ورود حقیقی (۲.۵۰ میلیارد تومان)",
     "ارزش معاملات امروز ۳.۲ برابر میانگین روزانه — پول هوشمند فعال",
     "سرانه خریدار ۲.۱۰× فروشنده و قدرت خریدار ۱.۸۰× — خریداران حقیقی سنگین‌تر"]),
  u(2, "فولاد", "فولاد مبارکه اصفهان", 12000, -3.1, 80e9, 2.1, 0, 2_200_000,
    [], [1_000_000, 950_000], -3.7e9, 0.45, 0.5, 15, 82, "put_strong",
    ["صف فروش ۲٬۲۰۰٬۰۰۰ سهم — در حال سنگین‌شدن: از میانگین اخیر (۹۷۵٬۰۰۰) بالاتر رفته",
     "خروج حقیقی (۳.۷۰ میلیارد تومان)",
     "سرانه فروشنده ۲.۲۰× خریدار — فروشندگان حقیقی قوی‌تر"]),
  u(3, "خساپا", "ایران‌خودرو", 3100, 2.2, 25e9, 1.4, 600_000, 0,
    [800_000, 780_000], [], 1.2e9, 1.3, 1.2, 61, 30, "call",
    ["صف خرید ۶۰۰٬۰۰۰ سهم — در حال جمع‌شدن: از میانگین اخیر (۷۹۰٬۰۰۰) پایین‌تر آمده",
     "ورود حقیقی (۱.۲۰ میلیارد تومان)"]),
  u(4, "شپدرو", "پتروشیمی زاگرس", 7600, 0.8, 30e9, 1.05, 0, 0,
    [], [], 0.3e9, 1.0, 1.0, 52, 48, "neutral",
    []),
  u(5, "وبملت", "ملت", 9000, 1.9, 60e9, 2.8, 0, 0,
    [400_000], [], 2.2e9, 1.6, 1.5, 58, 35, "call",
    ["صف خرید تخلیه شد (میانگین اخیر ۴۰۰٬۰۰۰) — تقاضا مصرف/پر شد",
     "ورود حقیقی (۲.۲۰ میلیارد تومان)"]),
];

const mkOpt = (i: number, uaIdx: number, symbol: string, kind: "call" | "put", strike: number, underlying: string, uaCode: string): OptionRow => ({
  ins_code: `mock-opt-${i}`,
  symbol, isin: `IRR3O0101CRL${uaIdx}${i}`,
  kind, underlying_symbol: underlying, ua_ins_code: `mock-ua-${uaIdx}`,
  strike,
  premium_last: 220 + i * 3,
  premium_close: 210 + i * 3,
  days_to_expiry: 12 + (i % 5),
  day_value_toman: 5e8 + i * 2e7,
  day_volume: 900 + i * 30,
  day_trades: 120 + i * 5,
  break_even: strike + 220,
  dist_to_be_pct: (i % 3 - 1) * 3.5,
  moneyness: ["ITM", "ATM", "OTM"][i % 3],
  open_interest: 1500 + i * 40,
});

const options: OptionRow[] = [];
let oi = 0;
underlyings.forEach((base, bi) => {
  for (const kind of ["call", "put"] as const) {
    for (const s of [8200, 8500, 8800]) {
      oi++;
      options.push(mkOpt(oi, bi + 1, `ض${base.symbol.slice(0, 3)}${s}${kind === "call" ? "خ" : "ف"}`, kind, s, base.symbol, `mock-ua-${bi + 1}`));
    }
  }
});

export const MOCK_UPDATE: RadarUpdate = {
  underlyings,
  options,
  status: {
    state: "online",
    last_update_ms: now,
    last_update_fa: "12:45:03",
    market_open: true,
    universe_size: underlyings.length,
    consecutive_failures: 0,
  },
};

export const MOCK_SETTINGS: Settings = {
  avg_days: 20,
  momentum_window_min: 15,
  flow_side: "individual",
  min_option_value_toman: 1e9,
  side_filter: "all",
  price_basis: "close",
  refresh_secs: "sec30",
  min_per_capita_ratio: 1.0,
  min_buyer_power: 1.0,
  min_volume_jump: 1.5,
};
