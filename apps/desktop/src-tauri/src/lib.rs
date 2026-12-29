use std::sync::Mutex;

use serde::Serialize;
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager, WindowEvent,
};
use weclean_core::{
    apply, discover, export_schedule, export_windows_powershell, load_history, preview, scan,
    validate_custom_path, CleanConfig, CleanPlan, CleanResult, DiscoveryContext, HistoryLog,
    HostPlatform, ScanReport, ScheduleExport,
};

struct AppState {
    ctx: Mutex<DiscoveryContext>,
    config: Mutex<CleanConfig>,
}

#[derive(Serialize)]
struct RuntimeInfo {
    platform: String,
    home: String,
    data_dir: String,
    config: CleanConfig,
}

fn map_err(err: impl ToString) -> String {
    err.to_string()
}

fn with_runtime<T>(
    state: &AppState,
    f: impl FnOnce(&DiscoveryContext, &CleanConfig) -> weclean_core::Result<T>,
) -> Result<T, String> {
    let ctx = state.ctx.lock().map_err(map_err)?;
    let config = state.config.lock().map_err(map_err)?;
    f(&ctx, &config).map_err(map_err)
}

#[tauri::command]
fn get_runtime(state: tauri::State<AppState>) -> Result<RuntimeInfo, String> {
    let ctx = state.ctx.lock().map_err(map_err)?;
    let config = state.config.lock().map_err(map_err)?;
    Ok(RuntimeInfo {
        platform: ctx.platform.as_str().to_string(),
        home: ctx.home.display().to_string(),
        data_dir: ctx.data_dir.display().to_string(),
        config: config.clone(),
    })
}

#[tauri::command]
fn scan_now(state: tauri::State<AppState>) -> Result<ScanReport, String> {
    with_runtime(&state, scan)
}

#[tauri::command]
fn preview_clean(state: tauri::State<AppState>) -> Result<CleanPlan, String> {
    with_runtime(&state, preview)
}

#[tauri::command]
fn apply_clean(state: tauri::State<AppState>, dry_run: bool) -> Result<CleanResult, String> {
    with_runtime(&state, |ctx, config| apply(ctx, config, dry_run))
}

#[tauri::command]
fn get_config(state: tauri::State<AppState>) -> Result<CleanConfig, String> {
    state.config.lock().map(|c| c.clone()).map_err(map_err)
}

#[tauri::command]
fn save_config(state: tauri::State<AppState>, config: CleanConfig) -> Result<CleanConfig, String> {
    let ctx = state.ctx.lock().map_err(map_err)?;
    let mut probe = ctx.clone();
    probe.custom_paths.clear();
    let discovered = discover(&probe);
    let allowed_roots: Vec<_> = discovered
        .roots
        .iter()
        .filter(|root| root.exists)
        .map(|root| root.path.clone())
        .collect();
    for custom in &config.custom_paths {
        validate_custom_path(custom, &ctx, &allowed_roots)
            .map_err(|reason| format!("自定义路径被拒绝: {} ({reason})", custom.display()))?;
    }
    config.save(&ctx.config_path()).map_err(map_err)?;
    drop(ctx);
    {
        let mut ctx = state.ctx.lock().map_err(map_err)?;
        ctx.custom_paths = config.custom_paths.clone();
    }
    let mut current = state.config.lock().map_err(map_err)?;
    *current = config.clone();
    Ok(config)
}

#[tauri::command]
fn get_history(state: tauri::State<AppState>) -> Result<HistoryLog, String> {
    let ctx = state.ctx.lock().map_err(map_err)?;
    load_history(&ctx.history_path()).map_err(map_err)
}

#[tauri::command]
fn export_weekly_schedule(
    state: tauri::State<AppState>,
    platform: Option<String>,
) -> Result<ScheduleExport, String> {
    let config = state.config.lock().map_err(map_err)?;
    let ctx = state.ctx.lock().map_err(map_err)?;
    let platform = match platform.as_deref() {
        Some("macos") => HostPlatform::Macos,
        Some("windows") => HostPlatform::Windows,
        _ => match ctx.platform {
            HostPlatform::Other => HostPlatform::Macos,
            other => other,
        },
    };
    let program = std::env::current_exe()
        .ok()
        .and_then(|p| {
            p.parent().map(|dir| {
                dir.join(if cfg!(windows) {
                    "weclean.exe"
                } else {
                    "weclean"
                })
            })
        })
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "weclean".into());
    export_schedule(platform, &config.schedule, &program).map_err(map_err)
}

#[tauri::command]
fn export_windows_schedule_ps(state: tauri::State<AppState>) -> Result<String, String> {
    let config = state.config.lock().map_err(map_err)?;
    export_windows_powershell(&config.schedule, "weclean.exe").map_err(map_err)
}

fn show_main(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut ctx = DiscoveryContext::from_system();
    let config = CleanConfig::load_from_context(&ctx).unwrap_or_default();
    ctx.custom_paths = config.custom_paths.clone();

    tauri::Builder::default()
        .manage(AppState {
            ctx: Mutex::new(ctx),
            config: Mutex::new(config),
        })
        .invoke_handler(tauri::generate_handler![
            get_runtime,
            scan_now,
            preview_clean,
            apply_clean,
            get_config,
            save_config,
            get_history,
            export_weekly_schedule,
            export_windows_schedule_ps
        ])
        .setup(|app| {
            let show = MenuItem::with_id(app, "show", "打开 WeClean", true, None::<&str>)?;
            let scan_item = MenuItem::with_id(app, "scan", "立即扫描", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &scan_item, &quit])?;

            let mut tray = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("WeClean 微信清理")
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" | "scan" => show_main(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main(tray.app_handle());
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .run(tauri::generate_context!())
        .expect("启动 WeClean 失败");
}
