//! App bootstrap: state, Tauri commands, the ticker loop and window setup.

mod api;
mod config;
mod db;
mod dto;
mod engine;
mod radar;

use std::sync::Arc;
use std::time::Duration;

use parking_lot::RwLock;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::api::TsetmcClient;
use crate::config::Settings;
use crate::db::Db;
use crate::dto::{ConnState, RadarUpdate, StatusEvent};
use crate::radar::{is_market_open, Radar};

/// Shared state managed by Tauri (Send+Sync).
pub struct AppCtx {
    pub settings: RwLock<Settings>,
    pub radar: Radar,
    pub last: RwLock<Option<RadarUpdate>>,
    pub consecutive_failures: RwLock<u32>,
}

#[tauri::command]
fn get_settings(ctx: State<AppCtx>) -> Result<Settings, String> {
    Ok(ctx.settings.read().clone())
}

#[tauri::command]
fn set_settings(ctx: State<AppCtx>, settings: Settings) -> Result<Settings, String> {
    let s = settings.sanitized();
    let json = serde_json::to_string(&s).map_err(|e| e.to_string())?;
    let _ = ctx.radar.db.kv_set("settings", &json);
    *ctx.settings.write() = s.clone();
    Ok(s)
}

#[tauri::command]
fn get_dashboard(ctx: State<AppCtx>) -> Result<RadarUpdate, String> {
    ctx.last
        .read()
        .clone()
        .ok_or_else(|| "no data yet — radar is starting".to_string())
}

#[tauri::command]
fn get_history(ctx: State<AppCtx>, ins_code: String, days: u32) -> Result<Value, String> {
    let rows = ctx
        .radar
        .db
        .daily_history(&ins_code, days as usize)
        .map_err(|e| e.to_string())?;
    serde_json::to_value(rows).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_snapshots(ctx: State<AppCtx>, ins_code: String, since_ms: i64) -> Result<Value, String> {
    let rows = ctx
        .radar
        .db
        .snapshots_since(&ins_code, since_ms)
        .map_err(|e| e.to_string())?;
    serde_json::to_value(rows).map_err(|e| e.to_string())
}

/// Manual refresh: run one immediate cycle outside the ticker.
#[tauri::command]
async fn trigger_refresh(app: AppHandle) -> Result<(), String> {
    let ctx = app.state::<AppCtx>();
    let settings = ctx.settings.read().clone();
    match ctx.radar.cycle(&app, &settings).await {
        Ok(update) => {
            *ctx.last.write() = Some(update.clone());
            *ctx.consecutive_failures.write() = 0;
            let _ = app.emit("radar://update", update);
            Ok(())
        }
        Err(e) => {
            emit_degraded(&app, &e.to_string());
            Err(e.to_string())
        }
    }
}

fn emit_degraded(app: &AppHandle, msg: &str) {
    let ctx = app.state::<AppCtx>();
    let mut failures = ctx.consecutive_failures.write();
    *failures += 1;
    let state = if *failures >= 8 { ConnState::Offline } else { ConnState::Degraded };
    tracing::warn!("radar cycle failed ({failures} consecutive): {msg}");
    let _ = app.emit(
        "radar://status",
        StatusEvent {
            state,
            last_update_ms: 0,
            last_update_fa: String::new(),
            market_open: is_market_open(),
            universe_size: 0,
            consecutive_failures: *failures,
        },
    );
}

/// The forever loop: refresh at the user's cadence while the market is open; slow lane (10 min)
/// when closed so the UI keeps showing market state without hammering the API.
async fn ticker(app: AppHandle) {
    loop {
        let ctx = app.state::<AppCtx>();
        let settings = ctx.settings.read().clone();
        let cadence = if is_market_open() {
            settings.refresh_secs.as_secs()
        } else {
            600
        };
        match ctx.radar.cycle(&app, &settings).await {
            Ok(update) => {
                *ctx.last.write() = Some(update.clone());
                *ctx.consecutive_failures.write() = 0;
                let _ = app.emit("radar://update", update);
            }
            Err(e) => emit_degraded(&app, &e.to_string()),
        }
        drop(ctx);
        tokio::time::sleep(Duration::from_secs(cadence)).await;
    }
}

pub fn run() {
    // Minimal logging to a file next to the exe (portable) or in the data dir,
    // so "it just closes" is always diagnosable after the fact.
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_writer(std::io::stderr)
        .init();
    // Guard the whole bootstrap: if anything in setup fails (DB open, settings read, dir creation)
    // we show a readable popup instead of exiting silently (the old "opens then closes" bug).
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            // Portable mode: when `portable.flag` sits next to the exe, keep the DB
            // in a `data` folder beside the binary instead of AppData\Roaming.
            let exe_dir = std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|p| p.to_path_buf()));
            let dir: std::path::PathBuf = match exe_dir {
                Some(dir) if dir.join("portable.flag").exists() => dir.join("data"),
                _ => app.path().app_data_dir()?,
            };
            std::fs::create_dir_all(&dir)?;
            let db = Db::open(&dir.join("optinex.db"))?;
            // prune snapshots older than 2 days at boot (keeps the DB tiny)
            let now_ts = chrono::Local::now().timestamp_millis();
            let _ = db.prune_snapshots(now_ts - 2 * 86_400_000);
            let settings = db
                .kv_get("settings")?
                .and_then(|s| serde_json::from_str::<Settings>(&s).ok())
                .map(|s| s.sanitized())
                .unwrap_or_default();
            app.manage(AppCtx {
                settings: RwLock::new(settings),
                radar: Radar {
                    client: TsetmcClient::new("https://cdn.tsetmc.com/api", 4.0, 25),
                    db: Arc::new(db),
                },
                last: RwLock::new(None),
                consecutive_failures: RwLock::new(0),
            });
            tauri::async_runtime::spawn(ticker(app.handle().clone()));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            set_settings,
            get_dashboard,
            get_history,
            get_snapshots,
            trigger_refresh
        ]);
    if let Err(e) = builder.run(tauri::generate_context!()) {
        // windows_subsystem=windows builds have no console: a panic here is invisible.
        // Surface it in a native message box so the user sees why the app died.
        eprintln!("fatal: {e}");
        #[cfg(target_os = "windows")]
        unsafe {
            // rfd is not a dependency; use the Windows MessageBoxW API directly.
            message_box_w(format!("OptiNex failed to start:\n\n{e}"));
        }
    }
}

/// Plain Win32 MessageBoxW call (no extra crate): shows a fatal-startup dialog.
#[cfg(target_os = "windows")]
unsafe fn message_box_w(text: String) {
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(hwnd: *mut core::ffi::c_void, text: *const u16, caption: *const u16, kind: u32);
    }
    let text_utf16: Vec<u16> = text.encode_utf16().collect();
    let caption: Vec<u16> = "OptiNex".encode_utf16().collect();
    MessageBoxW(
        core::ptr::null_mut(),
        text_utf16.as_ptr(),
        caption.as_ptr(),
        0x00000030, // MB_ICONERROR
    );
}
