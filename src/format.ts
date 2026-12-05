// Persian number/date formatting helpers.
const faDigits = ["۰","۱","۲","۳","۴","۵","۶","۷","۸","۹"];
export const toFa = (s: string | number) =>
  String(s).replace(/\d/g, (d) => faDigits[+d]);

// Group with the Persian thousands separator (٬ U+066C) so numbers read
// consistently with the backend's reason lines ("۱٬۵۰۰٬۰۰۰").
export const faInt = (n: number) =>
  toFa(Math.round(n).toLocaleString("en-US")).replace(/,/g, "٬");

export const faFixed = (n: number, d = 2) =>
  toFa(n.toLocaleString("en-US", { minimumFractionDigits: d, maximumFractionDigits: d })).replace(/,/g, "٬");

// Toman magnitudes: میلیارد / میلیون
export const faMoney = (toman: number) => {
  const a = Math.abs(toman);
  if (a >= 1e9) return `${faFixed(toman / 1e9, 2)} میلیارد`;
  if (a >= 1e6) return `${faFixed(toman / 1e6, 1)} میلیون`;
  if (a >= 1e3) return `${faFixed(toman / 1e3, 1)} هزار`;
  return faInt(toman);
};

export const faPct = (n: number) => `${faFixed(n, 1)}٪`;

/// Signed percent with Persian digits — "‎+۲.۳٪" / "−۱.۱٪".
export const faPctSigned = (n: number) =>
  `${n > 0 ? "+" : n < 0 ? "−" : ""}${faFixed(Math.abs(n), 1)}٪`;

/// Clock label (HH:MM) from a "HH:MM:SS" backend string.
export const faClock = (iso: string) => toFa((iso || "").split(":").slice(0, 2).join(":"));
