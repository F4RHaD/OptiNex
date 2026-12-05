//! Local SQLite persistence: snapshots (intraday acceleration), daily history and settings.

use std::path::Path;

use parking_lot::Mutex;
use rusqlite::{params, Connection, OpenFlags};
use serde::{Deserialize, Serialize};

use crate::dto::StatusEvent;

/// One intraday observation of an underlying (for the momentum window and queue tracking).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapRow {
    pub ins_code: String,
    /// Unix millis of the snapshot.
    pub ts_ms: i64,
    pub last_price: f64,
    pub close_price: f64,
    pub day_value_toman: f64,
    pub day_volume: f64,
    pub buy_queue_volume: f64,
    pub sell_queue_volume: f64,
    /// Net flow (persona-combined) at that moment, Toman.
    pub net_flow_toman: f64,
}

/// Daily aggregated money-flow / price of an underlying (from ClientTypeHistory + ClosingPrice).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailyRow {
    pub ins_code: String,
    /// YYYYMMDD Gregorian int (dEven) — keeps TSETMC's native key.
    pub d_even: i64,
    pub close_price: f64,
    pub day_value_toman: f64,
    pub day_volume: f64,
    pub ind_buy_value: f64,
    pub ind_sell_value: f64,
    pub leg_buy_value: f64,
    pub leg_sell_value: f64,
    pub ind_buy_volume: f64,
    pub ind_sell_volume: f64,
    pub leg_buy_volume: f64,
    pub leg_sell_volume: f64,
}

pub struct Db {
    conn: Mutex<Connection>,
}

impl Db {
    /// Open (create if missing) the DB under the app-data dir; WAL for cheap concurrent reads.
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE,
        )?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS snapshots (
                ins_code TEXT NOT NULL,
                ts_ms    INTEGER NOT NULL,
                last_price REAL NOT NULL,
                close_price REAL NOT NULL,
                day_value_toman REAL NOT NULL,
                day_volume REAL NOT NULL,
                buy_queue_volume REAL NOT NULL,
                sell_queue_volume REAL NOT NULL,
                net_flow_toman REAL NOT NULL,
                PRIMARY KEY (ins_code, ts_ms)
            );
            CREATE INDEX IF NOT EXISTS idx_snap_ts ON snapshots(ts_ms);
            CREATE TABLE IF NOT EXISTS daily (
                ins_code TEXT NOT NULL,
                d_even INTEGER NOT NULL,
                close_price REAL NOT NULL,
                day_value_toman REAL NOT NULL,
                day_volume REAL NOT NULL,
                ind_buy_value REAL NOT NULL,
                ind_sell_value REAL NOT NULL,
                leg_buy_value REAL NOT NULL,
                leg_sell_value REAL NOT NULL,
                ind_buy_volume REAL NOT NULL,
                ind_sell_volume REAL NOT NULL,
                leg_buy_volume REAL NOT NULL,
                leg_sell_volume REAL NOT NULL,
                PRIMARY KEY (ins_code, d_even)
            );
            CREATE TABLE IF NOT EXISTS kv (key TEXT PRIMARY KEY, value TEXT NOT NULL);
            "#,
        )?;
        Ok(Self { conn: Mutex::new(conn) })
    }

    pub fn insert_snapshots(&self, rows: &[SnapRow]) -> rusqlite::Result<usize> {
        let mut conn = self.conn.lock();
        let mut n = 0;
        let tx = conn.unchecked_transaction()?;
        {
            let mut stmt = conn.prepare_cached(
                "INSERT OR REPLACE INTO snapshots VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            )?;
            for r in rows {
                n += stmt.execute(params![
                    r.ins_code,
                    r.ts_ms,
                    r.last_price,
                    r.close_price,
                    r.day_value_toman,
                    r.day_volume,
                    r.buy_queue_volume,
                    r.sell_queue_volume,
                    r.net_flow_toman
                ])?;
            }
        }
        tx.commit()?;
        Ok(n)
    }

    /// Snapshots of one instrument inside [since_ms, now], oldest first.
    pub fn snapshots_since(&self, ins_code: &str, since_ms: i64) -> rusqlite::Result<Vec<SnapRow>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare_cached(
            "SELECT ins_code, ts_ms, last_price, close_price, day_value_toman, day_volume,
                    buy_queue_volume, sell_queue_volume, net_flow_toman
             FROM snapshots WHERE ins_code = ?1 AND ts_ms >= ?2 ORDER BY ts_ms ASC",
        )?;
        let rows = stmt.query_map(params![ins_code, since_ms], |r| {
            Ok(SnapRow {
                ins_code: r.get(0)?,
                ts_ms: r.get(1)?,
                last_price: r.get(2)?,
                close_price: r.get(3)?,
                day_value_toman: r.get(4)?,
                day_volume: r.get(5)?,
                buy_queue_volume: r.get(6)?,
                sell_queue_volume: r.get(7)?,
                net_flow_toman: r.get(8)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Purge intraday snapshots older than keep_from_ms (keeps DB tiny).
    pub fn prune_snapshots(&self, keep_from_ms: i64) -> rusqlite::Result<usize> {
        self.conn
            .lock()
            .execute("DELETE FROM snapshots WHERE ts_ms < ?1", params![keep_from_ms])
    }

    pub fn upsert_daily(&self, rows: &[DailyRow]) -> rusqlite::Result<usize> {
        let mut conn = self.conn.lock();
        let mut n = 0;
        let tx = conn.unchecked_transaction()?;
        {
            let mut stmt = conn.prepare_cached(
                "INSERT OR REPLACE INTO daily VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
            )?;
            for r in rows {
                n += stmt.execute(params![
                    r.ins_code,
                    r.d_even,
                    r.close_price,
                    r.day_value_toman,
                    r.day_volume,
                    r.ind_buy_value,
                    r.ind_sell_value,
                    r.leg_buy_value,
                    r.leg_sell_value,
                    r.ind_buy_volume,
                    r.ind_sell_volume,
                    r.leg_buy_volume,
                    r.leg_sell_volume
                ])?;
            }
        }
        tx.commit()?;
        Ok(n)
    }

    /// Last `days` daily rows for the average (newest first).
    pub fn daily_history(&self, ins_code: &str, days: usize) -> rusqlite::Result<Vec<DailyRow>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare_cached(
            "SELECT ins_code, d_even, close_price, day_value_toman, day_volume,
                    ind_buy_value, ind_sell_value, leg_buy_value, leg_sell_value,
                    ind_buy_volume, ind_sell_volume, leg_buy_volume, leg_sell_volume
             FROM daily WHERE ins_code = ?1 ORDER BY d_even DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![ins_code, days as i64], |r| {
            Ok(DailyRow {
                ins_code: r.get(0)?,
                d_even: r.get(1)?,
                close_price: r.get(2)?,
                day_value_toman: r.get(3)?,
                day_volume: r.get(4)?,
                ind_buy_value: r.get(5)?,
                ind_sell_value: r.get(6)?,
                leg_buy_value: r.get(7)?,
                leg_sell_value: r.get(8)?,
                ind_buy_volume: r.get(9)?,
                ind_sell_volume: r.get(10)?,
                leg_buy_volume: r.get(11)?,
                leg_sell_volume: r.get(12)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Highest dEven stored for an instrument (0 when none).
    pub fn last_daily_deven(&self, ins_code: &str) -> rusqlite::Result<i64> {
        self.conn.lock().query_row(
            "SELECT COALESCE(MAX(d_even), 0) FROM daily WHERE ins_code = ?1",
            params![ins_code],
            |r| r.get(0),
        )
    }

    pub fn kv_set(&self, key: &str, value: &str) -> rusqlite::Result<()> {
        self.conn
            .lock()
            .execute("INSERT OR REPLACE INTO kv VALUES (?1, ?2)", params![key, value])?;
        Ok(())
    }

    pub fn kv_get(&self, key: &str) -> rusqlite::Result<Option<String>> {
        // query_row errors with QueryReturnedNoRows when the key is missing (first run);
        // treat that as None instead of aborting the whole app setup.
        let conn = self.conn.lock();
        let mut stmt = conn.prepare("SELECT value FROM kv WHERE key = ?1")?;
        let mut rows = stmt.query(params![key])?;
        Ok(match rows.next()? {
            Some(row) => Some(row.get(0)?),
            None => None,
        })
    }

    /// Keep the last status for the UI.
    pub fn save_status(&self, st: &StatusEvent) -> rusqlite::Result<()> {
        self.kv_set("last_status", &serde_json::to_string(st).unwrap_or_default())
    }
}
