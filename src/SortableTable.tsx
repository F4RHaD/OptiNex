import React, { useMemo, useState } from "react";

export interface Column<T> {
  key: string;
  title: string;
  render: (row: T) => React.ReactNode;
  sortVal?: (row: T) => string | number;
  align?: "start" | "end";
}

export default function SortableTable<T extends object>({
  columns, rows, initialSort, rowKey, onRowClick,
}: {
  columns: Column<T>[];
  rows: T[];
  initialSort?: { key: string; dir: 1 | -1 };
  rowKey: (row: T) => string;
  onRowClick?: (row: T) => void;
}) {
  const [sort, setSort] = useState<{ key: string; dir: 1 | -1 } | null>(initialSort ?? null);
  const sorted = useMemo(() => {
    if (!sort) return rows;
    const col = columns.find((c) => c.key === sort.key);
    if (!col?.sortVal) return rows;
    const cp = [...rows];
    cp.sort((a, b) => {
      const va = col.sortVal!(a), vb = col.sortVal!(b);
      return (va > vb ? 1 : va < vb ? -1 : 0) * sort.dir;
    });
    return cp;
  }, [rows, sort, columns]);

  const click = (key: string) => setSort((s) =>
    s?.key === key ? { key, dir: s.dir === 1 ? -1 : 1 } : { key, dir: -1 });

  return (
    <table className="tbl">
      <thead>
        <tr>
          {columns.map((c) => (
            <th key={c.key} onClick={() => c.sortVal && click(c.key)} style={{ textAlign: c.align === "end" ? "left" : "right" }}>
              {c.title}
              {sort?.key === c.key && <span className="arrow"> {sort.dir === -1 ? "▼" : "▲"}</span>}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {sorted.map((r) => (
          <tr key={rowKey(r)} className={onRowClick ? "clickable" : undefined} onClick={() => onRowClick?.(r)}>
            {columns.map((c) => (
              <td key={c.key} className={c.align === "end" ? "num" : undefined}>{c.render(r)}</td>
            ))}
          </tr>
        ))}
        {sorted.length === 0 && (
          <tr><td colSpan={columns.length} style={{ color: "var(--muted)", textAlign: "center", padding: 24 }}>
            در انتظار داده‌های بازار…
          </td></tr>
        )}
      </tbody>
    </table>
  );
}
