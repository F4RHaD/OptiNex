import React, { useEffect, useState, useCallback } from "react";
import type { RadarUpdate, Settings, SignalKind, UnderlyingRow, OptionRow } from "./types";
import { getDashboard, getSettings, saveSettings, triggerRefresh, hasTauri } from "./api";
import { faInt, faFixed, faMoney, faPct, toFa, faClock } from "./format";
import SortableTable, { Column } from "./SortableTable";

const SIGNAL_FA: Record<SignalKind, string> = {
  call_strong: "شکار Call قوی", call: "شکار Call", put_strong: "شکار Put قوی",
  put: "شکار Put", neutral: "بی‌طرف",
};

const signalBadge = (s: SignalKind) => <span className={`badge ${s}`}>{SIGNAL_FA[s]}</span>;

const scoreBar = (v: number, color: string) => (
  <>
    <span className="num" style={{ marginLeft: 6 }}>{faFixed(v, 0)}</span>
    <span className="scorebar"><i style={{ width: `${Math.min(v, 100)}%`, background: color }} /></span>
  </>
);

export default function App() {
  const [data, setData] = useState<RadarUpdate | null>(null);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [tab, setTab] = useState<"u" | "o" | "s">("u");
  const [draft, setDraft] = useState<Settings | null>(null);
  const [saved, setSaved] = useState(false);

  const refresh = useCallback(() => { triggerRefresh().catch(() => {}); }, []);

  useEffect(() => {
    getDashboard().then(setData).catch(() => {});
    getSettings().then((s) => { setSettings(s); setDraft(s); }).catch(() => {});
    const t = setInterval(() => { getDashboard().then(setData).catch(() => {}); }, 4000);
    return () => clearInterval(t);
  }, []);

  useEffect(() => {
    if (!hasTauri) return;
    let un: (() => void) | undefined;
    const p = import("@tauri-apps/api/event").then((m) => {
      return m.listen<RadarUpdate>("radar://update", (e) => setData(e.payload));
    });
    p.then((f) => { un = f; }).catch(() => {});
    return () => { p.then((f) => f()).catch(() => {}); };
  }, []);

  const applySettings = async () => {
    if (!draft) return;
    try { const s = await saveSettings(draft); setSettings(s); setDraft(s); setSaved(true); setTimeout(() => setSaved(false), 2000); refresh(); } catch { /* backend absent */ }
  };

  const st = data?.status;
  const led = st ? (st.state === "online" ? "on" : st.state === "offline" ? "off" : st.state === "degraded" ? "deg" : "closed") : "closed";
  const stateFa = st ? ({ online: "آنلاین", offline: "قطع اتصال", degraded: "اتصال ضعیف", market_closed: "بازار بسته" }[st.state]) : "در حال شروع…";

  // Columns: underlying table
  const uCols: Column<UnderlyingRow>[] = [
    { key: "symbol", title: "نماد", render: (r) => <b>{r.symbol || r.name.slice(0, 12)}</b>, sortVal: (r) => r.symbol },
    { key: "last", title: "آخرین", render: (r) => <span className="num">{faFixed(r.last_price / 1000, 0)}</span>, sortVal: (r) => r.last_price },
    { key: "chg", title: "٪ تغییر", render: (r) => { const p = (r.last_price - r.yesterday_price) / r.yesterday_price * 100; return <span className={`num ${p >= 0 ? "pos" : "neg"}`}>{faPct(p)}</span>; }, sortVal: (r) => (r.last_price - r.yesterday_price) / (r.yesterday_price || 1) },
    { key: "value", title: "ارزش معاملات", render: (r) => <span className="num">{faMoney(r.day_value_toman)}</span>, sortVal: (r) => r.day_value_toman },
    { key: "ratio", title: "×میانگین ۲۰روزه", render: (r) => <span className="num">{faFixed(r.value_ratio, 1)}</span>, sortVal: (r) => r.value_ratio },
    { key: "flow", title: "خالص خرید حقیقی", render: (r) => <span className={`num ${r.net_flow_toman >= 0 ? "pos" : "neg"}`}>{faMoney(r.net_flow_toman)}</span>, sortVal: (r) => r.net_flow_toman },
    { key: "accel", title: "شتاب (تومان/دقیقه)", render: (r) => <span className="num">{faMoney(r.flow_accel_toman_min)}</span>, sortVal: (r) => r.flow_accel_toman_min },
    { key: "pcap", title: "سرانه خرید/فروش", render: (r) => <span className={`num ${r.per_capita_ratio >= 1 ? "pos" : "neg"}`}>{faFixed(r.per_capita_ratio, 2)}</span>, sortVal: (r) => r.per_capita_ratio },
    { key: "power", title: "قدرت خریدار", render: (r) => <span className={`num ${r.buyer_power >= 1 ? "pos" : "neg"}`}>{faFixed(r.buyer_power, 2)}</span>, sortVal: (r) => r.buyer_power },
    { key: "bq", title: "صف خرید", render: (r) => <span className={`num ${r.buy_queue_volume > 0 ? "pos" : ""}`}>{faInt(r.buy_queue_volume)}</span>, sortVal: (r) => r.buy_queue_volume },
    { key: "sq", title: "صف فروش", render: (r) => <span className={`num ${r.sell_queue_volume > 0 ? "neg" : ""}`}>{faInt(r.sell_queue_volume)}</span>, sortVal: (r) => r.sell_queue_volume },
    { key: "call", title: "امتیاز Call", render: (r) => scoreBar(r.call_score, "var(--up)"), sortVal: (r) => r.call_score },
    { key: "put", title: "امتیاز Put", render: (r) => scoreBar(r.put_score, "var(--down)"), sortVal: (r) => r.put_score },
    { key: "sig", title: "سیگنال", render: (r) => signalBadge(r.signal), sortVal: (r) => r.call_score - r.put_score },
  ];

  // Columns: options table
  const oCols: Column<OptionRow>[] = [
    { key: "symbol", title: "نماد قرارداد", render: (r) => <b>{r.symbol}</b>, sortVal: (r) => r.symbol },
    { key: "kind", title: "نوع", render: (r) => r.kind === "call" ? <span className="pos">اختیار خرید</span> : <span className="neg">اختیار فروش</span>, sortVal: (r) => r.kind },
    { key: "ua", title: "سهم پایه", render: (r) => r.underlying_symbol, sortVal: (r) => r.underlying_symbol },
    { key: "strike", title: "قیمت اعمال", render: (r) => <span className="num">{faInt(r.strike / 1000)}</span>, sortVal: (r) => r.strike },
    { key: "prem", title: "حقوق قرارداد", render: (r) => <span className="num">{faInt((r.premium_last || r.premium_close) / 1000)}</span>, sortVal: (r) => r.premium_last },
    { key: "be", title: "سر‌به‌سر", render: (r) => <span className="num">{faInt(r.break_even / 1000)}</span>, sortVal: (r) => r.break_even },
    { key: "dbe", title: "فاصله تا سربه‌سر", render: (r) => <span className={`num ${r.dist_to_be_pct >= 0 ? "pos" : "neg"}`}>{faPct(r.dist_to_be_pct)}</span>, sortVal: (r) => r.dist_to_be_pct },
    { key: "money", title: "وضعیت", render: (r) => r.moneyness, sortVal: (r) => r.moneyness },
    { key: "val", title: "ارزش روز", render: (r) => <span className="num">{faMoney(r.day_value_toman)}</span>, sortVal: (r) => r.day_value_toman },
    { key: "vol", title: "حجم", render: (r) => <span className="num">{faInt(r.day_volume)}</span>, sortVal: (r) => r.day_volume },
    { key: "dte", title: "روز تا سررسید", render: (r) => toFa(r.days_to_expiry), sortVal: (r) => r.days_to_expiry },
    { key: "oi", title: "موقعیت‌های باز", render: (r) => <span className="num">{faInt(r.open_interest)}</span>, sortVal: (r) => r.open_interest },
  ];

  return (
    <div className="app" dir="rtl">
      <div className="topbar">
        <div className="brand"><span className="dot" /> OptiNex <span className="muted">رادار اختیار معامله</span></div>
        <div className="spacer" />
        <div className="status-pill">
          <span className={`led ${led}`} />
          <span>{stateFa}</span>
          {st?.last_update_fa && <span className="muted">· {faClock(st.last_update_fa)}</span>}
          {st && <span className="muted">· {toFa(st.universe_size)} سهم پایه</span>}
        </div>
        <button className="btn" onClick={refresh}>به‌روزرسانی دستی</button>
      </div>
      <div className="tabs">
        <div className={`tab ${tab === "u" ? "active" : ""}`} onClick={() => setTab("u")}>سهم‌های پایه آپشن‌دار</div>
        <div className={`tab ${tab === "o" ? "active" : ""}`} onClick={() => setTab("o")}>قراردادهای اختیار معامله</div>
        <div className={`tab ${tab === "s" ? "active" : ""}`} onClick={() => setTab("s")}>تنظیمات و فیلترها</div>
      </div>
      <div className="content">
        {tab === "u" && <SortableTable columns={uCols} rows={data?.underlyings ?? []} rowKey={(r) => r.ins_code} initialSort={{ key: "call", dir: -1 }} />}
        {tab === "o" && <SortableTable columns={oCols} rows={data?.options ?? []} rowKey={(r) => r.ins_code} initialSort={{ key: "val", dir: -1 }} />}
        {tab === "s" && draft && (
          <div className="panel">
            <div className="card">
              <h3>پارامترهای تحلیل</h3>
              <div className="row"><label>دوره میانگین تاریخی (روز)</label><input type="number" min={5} max={60} value={draft.avg_days} onChange={(e) => setDraft({ ...draft, avg_days: +e.target.value })} /></div>
              <div className="row"><label>پنجره شتاب درون‌روزی (دقیقه)</label>
                <select value={draft.momentum_window_min} onChange={(e) => setDraft({ ...draft, momentum_window_min: +e.target.value })}>
                  {[5, 15, 30, 60].map((m) => <option key={m} value={m}>{toFa(m)}</option>)}
                </select></div>
              <div className="row"><label>نوع جریان پول</label>
                <select value={draft.flow_side} onChange={(e) => setDraft({ ...draft, flow_side: e.target.value as Settings["flow_side"] })}>
                  <option value="combined">ترکیبی</option><option value="individual">حقیقی</option><option value="legal">حقوقی</option>
                </select></div>
              <div className="row"><label>سطح به‌روزرسانی</label>
                <select value={draft.refresh_secs} onChange={(e) => setDraft({ ...draft, refresh_secs: e.target.value as Settings["refresh_secs"] })}>
                  <option value="sec15">۱۵ ثانیه</option><option value="sec30">۳۰ ثانیه</option><option value="sec60">۱ دقیقه</option><option value="sec120">۲ دقیقه</option>
                </select></div>
            </div>
            <div className="card">
              <h3>فیلترها</h3>
              <div className="row"><label>حداقل ارزش روزانه آپشن (میلیارد تومان)</label><input type="number" step="0.1" min={0} value={draft.min_option_value_toman / 1e9} onChange={(e) => setDraft({ ...draft, min_option_value_toman: +e.target.value * 1e9 })} /></div>
              <div className="row"><label>سمت معامله</label>
                <select value={draft.side_filter} onChange={(e) => setDraft({ ...draft, side_filter: e.target.value as Settings["side_filter"] })}>
                  <option value="all">همه (Call و Put)</option><option value="call">فقط Call</option><option value="put">فقط Put</option>
                </select></div>
              <div className="row"><label>مبنای سربه‌سر</label>
                <select value={draft.price_basis} onChange={(e) => setDraft({ ...draft, price_basis: e.target.value as Settings["price_basis"] })}>
                  <option value="close">قیمت پایانی</option><option value="last">آخرین قیمت</option>
                </select></div>
              <div className="row"><label>حداقل نسبت سرانه خرید/فروش</label><input type="number" step="0.1" value={draft.min_per_capita_ratio} onChange={(e) => setDraft({ ...draft, min_per_capita_ratio: +e.target.value })} /></div>
              <div className="row"><label>حداقل قدرت خریدار</label><input type="number" step="0.1" value={draft.min_buyer_power} onChange={(e) => setDraft({ ...draft, min_buyer_power: +e.target.value })} /></div>
              <div className="row"><label>حداقل ضریب جهش حجم</label><input type="number" step="0.1" value={draft.min_volume_jump} onChange={(e) => setDraft({ ...draft, min_volume_jump: +e.target.value })} /></div>
            </div>
            <div className="hint">پیش‌فرض کارشناسی: میانگین ۲۰ روزه، پنجره ۱۵ دقیقه، حداقل ارزش آپشن ۱ میلیارد تومان. تغییرات پس از ذخیره در چرخه بعدی رادار اعمال می‌شود.</div>
            <div style={{ gridColumn: "1 / -1", textAlign: "center", marginTop: 8 }}>
              <button className="btn primary" onClick={applySettings}>{saved ? "ذخیره شد ✓" : "ذخیره و اعمال"}</button>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
