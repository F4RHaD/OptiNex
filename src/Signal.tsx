import React from "react";
import type { UnderlyingRow, OptionRow, Settings } from "./types";
import { faFixed, faInt, faMoney, faPct, faPctSigned, toFa } from "./format";
import { openChart } from "./api";

const SIGNAL_FA: Record<string, string> = {
  call_strong: "شکار Call قوی",
  call: "شکار Call",
  put_strong: "شکار Put قوی",
  put: "شکار Put",
  neutral: "بی‌طرف",
};

export const signalBadge = (s: string) => <span className={`badge ${s}`}>{SIGNAL_FA[s] ?? s}</span>;

export const ScoreBar: React.FC<{ v: number; color: string }> = ({ v, color }) => (
  <span className="scorewrap">
    <span className="num">{faFixed(v, 0)}</span>
    <span className="scorebar"><i style={{ width: `${Math.min(v, 100)}%`, background: color }} /></span>
  </span>
);

/** One signal card in the feed: symbol + verdict + the reasons why, verbatim. */
export const SignalCard: React.FC<{ row: UnderlyingRow; onOpen: (r: UnderlyingRow) => void }> = ({ row, onOpen }) => {
  const bull = row.signal.startsWith("call");
  const strong = row.signal.endsWith("strong");
  return (
    <div className={`sigcard ${bull ? "bull" : "bear"} ${strong ? "strong" : ""}`} onClick={() => onOpen(row)}>
      <div className="sighead">
        <b>{row.symbol || row.name.slice(0, 14)}</b>
        <span className={`num ${row.last_price >= row.yesterday_price ? "pos" : "neg"}`}>
          {faPctSigned(((row.last_price - row.yesterday_price) / (row.yesterday_price || 1)) * 100)}
        </span>
        {signalBadge(row.signal)}
        <span className="muted num">{faFixed(bull ? row.call_score : row.put_score, 0)}/۱۰۰</span>
      </div>
      <ul className="reasons">
        {(row.reasons ?? []).map((r, i) => <li key={i}>{r}</li>)}
        {(row.reasons ?? []).length === 0 && <li className="muted">شواهد کافی برای سیگنال قوی نیست</li>}
      </ul>
    </div>
  );
};

/** Skeleton shimmer rows while the first cycle is in flight. */
export const Skeleton: React.FC<{ rows?: number }> = ({ rows = 4 }) => (
  <div className="skeleton" aria-label="در حال دریافت داده‌های بازار">
    {Array.from({ length: rows }).map((_, i) => (
      <div key={i} className="skrow">
        <span className="sk sk-line" style={{ width: `${34 + (i * 13) % 30}%` }} />
        <span className="sk sk-bar" />
      </div>
    ))}
    <div className="sk-note">در حال دریافت داده‌های بازار از TSETMC… (چرخه اول چند ثانیه طول می‌کشد)</div>
  </div>
);

const KV: React.FC<{ label: string; children: React.ReactNode; className?: string }> = ({ label, children, className }) => (
  <div className={`kv ${className ?? ""}`}><span>{label}</span><span className="num">{children}</span></div>
);

/** Slide-in details panel of a clicked underlying: stats + its option contracts. */
export const DetailsPanel: React.FC<{
  row: UnderlyingRow;
  options: OptionRow[];
  basis: Settings["price_basis"];
  onClose: () => void;
}> = ({ row, options, basis, onClose }) => {
  const mine = options.filter((o) => o.ua_ins_code === row.ins_code);
  const chg = ((row.last_price - row.yesterday_price) / (row.yesterday_price || 1)) * 100;
  return (
    <div className="details" dir="rtl">
      <div className="dhead">
        <div className="dtitles">
          <b className="dsym">{row.symbol || "—"}</b>
          <span className="muted">{row.name}</span>
        </div>
        <div className="dnums">
          <span className="num">{faInt(row.last_price / 1000)}</span>
          <span className={`num ${chg >= 0 ? "pos" : "neg"}`}>{faPctSigned(chg)}</span>
          <button className="btn" onClick={() => openChart(row.isin, row.symbol || row.name).catch(() => {})}>نمودار در مفید ↗</button>
          <button className="btn" onClick={onClose}>بستن ✕</button>
        </div>
      </div>
      <div className="dgrid">
        <KV label="آخرین قیمت">{faInt(row.last_price / 1000)}</KV>
        <KV label="قیمت پایانی">{faInt(row.close_price / 1000)}</KV>
        <KV label="دیروز">{faInt(row.yesterday_price / 1000)}</KV>
        <KV label="ارزش معاملات">{faMoney(row.day_value_toman)} ت</KV>
        <KV label="×میانگین ۲۰ روزه">{faFixed(row.value_ratio, 1)}</KV>
        <KV label="تعداد معاملات">{faInt(row.day_trades)}</KV>
        <KV label="خالص جریان پول" className={row.net_flow_toman >= 0 ? "pos" : "neg"}>{faMoney(row.net_flow_toman)} ت</KV>
        <KV label="شتاب جریان">{faMoney(row.flow_accel_toman_min)} ت/دق</KV>
        <KV label="سرانه خرید/فروش">{faFixed(row.per_capita_ratio, 2)}</KV>
        <KV label="قدرت خریدار">{faFixed(row.buyer_power, 2)}</KV>
        <KV label="صف خرید" className={row.buy_queue_volume > 0 ? "pos" : ""}>{faInt(row.buy_queue_volume)}</KV>
        <KV label="صف فروش" className={row.sell_queue_volume > 0 ? "neg" : ""}>{faInt(row.sell_queue_volume)}</KV>
        <KV label="امتیاز Call"><ScoreBar v={row.call_score} color="var(--up)" /></KV>
        <KV label="امتیاز Put"><ScoreBar v={row.put_score} color="var(--down)" /></KV>
      </div>
      {row.reasons?.length ? (
        <div className="dreasons">
          <h4>چرا این سیگنال؟</h4>
          <ul className="reasons">{row.reasons.map((r, i) => <li key={i}>{r}</li>)}</ul>
        </div>
      ) : null}
      <h4 className="dopts">قراردادهای اختیار معامله ({toFa(mine.length)}) — سربه‌سر بر مبنا: {basis === "close" ? "قیمت پایانی" : "آخرین قیمت"}</h4>
      <table className="tbl">
        <thead><tr>
          <th>نماد</th><th>نوع</th><th>قیمت اعمال</th><th>آخرین</th><th>پایانی</th>
          <th>سربه‌سر</th><th>فاصله</th><th>وضعیت</th><th>ارزش روز</th><th>سررسید</th><th></th>
        </tr></thead>
        <tbody>
          {mine.map((o) => (
            <tr key={o.ins_code}>
              <td><b>{o.symbol}</b></td>
              <td>{o.kind === "call" ? <span className="pos">خرید</span> : <span className="neg">فروش</span>}</td>
              <td className="num">{faInt(o.strike / 1000)}</td>
              <td className="num">{faInt(o.premium_last / 1000)}</td>
              <td className="num">{faInt(o.premium_close / 1000)}</td>
              <td className="num">{faInt(o.break_even / 1000)}</td>
              <td className={`num ${o.dist_to_be_pct >= 0 ? "pos" : "neg"}`}>{faPct(o.dist_to_be_pct)}</td>
              <td>{o.moneyness}</td>
              <td className="num">{faMoney(o.day_value_toman)}</td>
              <td className="num">{toFa(o.days_to_expiry)} روز</td>
              <td>{o.isin ? <button className="mini" onClick={(e) => { e.stopPropagation(); openChart(o.isin, o.symbol).catch(() => {}); }}>نمودار ↗</button> : null}</td>
            </tr>
          ))}
          {mine.length === 0 && (
            <tr><td colSpan={11} className="muted" style={{ textAlign: "center", padding: 16 }}>قراردادی با فیلترهای فعلی نمایش داده نمی‌شود</td></tr>
          )}
        </tbody>
      </table>
    </div>
  );
};
