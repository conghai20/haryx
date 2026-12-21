//! HaryX for Windows: a tray app over the `haryx` CLI (plan: `docs/windows-app-plan.md`). The CLI owns
//! accounts and credentials; this app polls it, shows the result, and runs the commands the UI asks for.

mod account;
mod autostart;
mod autoswitch;
mod brain;
mod ci;
mod cli;
mod codex;
mod commands;
mod desktop;
mod install;
mod job;
mod login;
mod mascot;
mod models;
mod notify;
mod prefsync;
mod rules;
mod screen;
mod settings;
mod state;
mod swap;
mod sync;
mod team;
mod terminal_path;
mod terminals;
mod tray;
mod updater;
mod weekly;

use std::sync::Arc;

use tauri::Manager;

use crate::state::AppState;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            // A pinned Claude Desktop taskbar button relaunches HaryX with `--desktop <account>`.
            if argv.iter().any(|a| a == desktop::RELAUNCH_FLAG) {
                desktop::open_from_relaunch(app, &argv);
                return;
            }
            // A second launch (Start menu, autostart) opens the running app's dashboard.
            tray::show_dashboard(app, None);
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--background"]),
        ))
        .setup(|app| {
            let handle = app.handle().clone();
            let config_dir = handle.path().app_config_dir()?;
            let state = Arc::new(AppState::new(config_dir, commands::bundled_bin(&handle)));
            let prefs = state.prefs();
            app.manage(Arc::clone(&state));
            app.manage(login::Logins::default());
            app.manage(account::AccountLogin::default());
            app.manage(sync::Syncer::default());
            app.manage(desktop::Desktops::default());
            app.manage(codex::CodexWatch::default());
            app.manage(swap::SwapWatch::default());
            app.manage(brain::Brain::default());
            app.manage(ci::CiWatch::default());
            tray::build(&handle)?;
            state::start_loops(&handle, tray::update);
            tray::start_animation(&handle);
            desktop::start(&handle);
            let argv: Vec<String> = std::env::args().collect();
            desktop::open_from_relaunch(&handle, &argv);
            autostart::apply(&handle, &prefs);
            updater::start_loop(&handle);
            weekly::start_loop(&handle);
            codex::start(&handle);
            swap::start(&handle);
            sync::start_loop(&handle);
            brain::start_loop(&handle);
            ci::start_loop(&handle);
            if !prefs.live_usage_defaulted {
                default_live_usage(Arc::clone(&state));
            }
            if prefs.auto_switch_on_launch {
                let _ = commands::auto_start(handle.clone(), handle.state());
            }
            // Started by hand (not at login, not by a Desktop taskbar button): show the dashboard
            // once so the app is found.
            if !std::env::args().any(|a| a == "--background" || a == desktop::RELAUNCH_FLAG) {
                tray::show_dashboard(&handle, None);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::haryx,
            commands::haryx_json,
            commands::haryx_json_bundled,
            codex::codex_repair,
            commands::snapshot,
            commands::refresh,
            commands::set_prefs,
            commands::auto_start,
            commands::auto_stop,
            commands::open_terminal,
            commands::open_dashboard,
            commands::mappings,
            commands::reveal,
            commands::notify_test,
            commands::hide_flyout,
            commands::quit,
            commands::update_check,
            commands::update_download,
            commands::update_restart,
            commands::update_set,
            commands::open_link,
            commands::login_start,
            commands::install_start,
            commands::antigravity_login_start,
            commands::login_get,
            commands::login_send,
            commands::login_cancel,
            commands::login_dispose,
            commands::login_enter,
            commands::setup_token_start,
            commands::login_open,
            commands::account_login_start,
            commands::account_login_cancel,
            commands::account_login_open,
            commands::sync_now,
            commands::sync_after_change,
            commands::sync_info,
            commands::desktop_rows,
            team::team,
            ci::ci,
            brain::brain,
            brain::brain_generate_cancel,
            brain::brain_workflow_run_cancel,
            brain::brain_reveal,
            brain::brain_open_note,
            brain::brain_open_repo,
            terminal_path::terminal_command,
            terminal_path::add_to_path,
        ])
        .build(tauri::generate_context!())
        .expect("error while building HaryX")
        .run(|_app, event| {
            // Closing the dashboard keeps HaryX in the tray; only Quit ends it.
            if let tauri::RunEvent::ExitRequested { api, code, .. } = event
                && code.is_none()
            {
                api.prevent_exit();
            }
        });
}

/// Live usage is on by default: turn Claude Code's statusline bridge on once, in the background,
/// and remember that it was done (a later "off" in AI settings then stays off). A failure (no
/// haryx yet, an unreadable settings.json) is tried again on the next launch.
fn default_live_usage(state: Arc<AppState>) {
    std::thread::spawn(move || {
        let Ok(cli) = state.cli() else { return };
        if cli
            .json(&["ai", "statusline", "install", "--json"])
            .is_err()
        {
            return;
        }
        let mut prefs = state.prefs();
        prefs.live_usage_defaulted = true;
        if settings::save(&state.config_dir, &prefs).is_ok() {
            *state.prefs.lock().unwrap_or_else(|e| e.into_inner()) = prefs;
        }
    });
}
