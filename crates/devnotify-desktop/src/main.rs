use devnotify_cli::init::{
    apply_shell_selection, available_shells, load_companion, save_companion, shell_has_wrapper,
    CommandGroup, CompanionUpdate,
};
use devnotify_core::{ExecutionStatus, HistoryStore};
use serde::{Deserialize, Serialize};
use std::io::Cursor;
use std::path::Path;
use std::process::Command;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WebviewWindow};

#[derive(Debug, Serialize)]
struct ExecutionView {
    id: String,
    command: String,
    cwd: String,
    status: &'static str,
    exit_code: i32,
    duration_ms: u64,
    failure_excerpt: Option<String>,
    started_at_ms: i64,
    finished_at_ms: i64,
}

#[derive(Debug, Serialize)]
struct HistoryLocation {
    path: String,
    exists: bool,
}

#[tauri::command]
fn recent_executions(limit: Option<usize>) -> Result<Vec<ExecutionView>, String> {
    let db_path = HistoryStore::default_db_path().map_err(|error| error.to_string())?;
    if !db_path.exists() {
        return Ok(Vec::new());
    }

    let store = HistoryStore::open_read_only(db_path).map_err(|error| error.to_string())?;
    let records = store
        .list_recent(limit.unwrap_or(100).clamp(1, 100))
        .map_err(|error| error.to_string())?;

    Ok(records
        .into_iter()
        .map(|record| ExecutionView {
            id: record.id.to_string(),
            command: record.command,
            cwd: record.cwd,
            status: match record.status {
                ExecutionStatus::Succeeded => "succeeded",
                ExecutionStatus::Failed => "failed",
            },
            exit_code: record.exit_code,
            duration_ms: record.duration_ms,
            failure_excerpt: record.failure_excerpt,
            started_at_ms: record.started_at_ms,
            finished_at_ms: record.finished_at_ms,
        })
        .collect())
}

#[tauri::command]
fn open_in_terminal(cwd: String) -> Result<(), String> {
    let trimmed = cwd.trim();
    let path = Path::new(trimmed);
    if trimmed.is_empty() || !path.is_dir() {
        return Err("That working directory is no longer available.".into());
    }
    spawn_terminal(path)
}

#[cfg(windows)]
fn spawn_terminal(path: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NEW_CONSOLE: u32 = 0x00000010;

    if Command::new("wt.exe").arg("-d").arg(path).spawn().is_ok() {
        return Ok(());
    }

    Command::new("cmd.exe")
        .arg("/K")
        .current_dir(path)
        .creation_flags(CREATE_NEW_CONSOLE)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("Could not open a terminal: {error}"))
}

#[cfg(not(windows))]
fn spawn_terminal(path: &Path) -> Result<(), String> {
    let mut command = if cfg!(target_os = "macos") {
        let mut command = Command::new("open");
        command.args(["-a", "Terminal"]).arg(path);
        command
    } else {
        let mut command = Command::new("x-terminal-emulator");
        command.arg("--working-directory").arg(path);
        command
    };
    command
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("Could not open a terminal: {error}"))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ShellView {
    id: String,
    label: String,
    enabled: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SettingsView {
    enabled: bool,
    shells: Vec<ShellView>,
    groups: Option<Vec<CommandGroup>>,
    commands_persisted: bool,
    warnings: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SettingsUpdate {
    enabled: bool,
    shells: Vec<String>,
    groups: Option<Vec<CommandGroup>>,
    apply_shells: bool,
}

fn shell_views(saved: &Option<Vec<String>>) -> Vec<ShellView> {
    available_shells()
        .into_iter()
        .map(|shell| {
            let enabled = match saved {
                Some(tokens) => tokens.iter().any(|token| token == shell.token()),
                None => shell_has_wrapper(shell),
            };
            ShellView {
                id: shell.token().to_owned(),
                label: shell.label().to_owned(),
                enabled,
            }
        })
        .collect()
}

fn settings_view(warnings: Vec<String>) -> Result<SettingsView, String> {
    let document = load_companion().map_err(|error| error.to_string())?;
    Ok(SettingsView {
        enabled: document.enabled,
        shells: shell_views(&document.shells),
        groups: document.groups,
        commands_persisted: document.commands_persisted,
        warnings,
    })
}

#[tauri::command]
fn companion_settings() -> Result<SettingsView, String> {
    settings_view(Vec::new())
}

#[tauri::command]
fn save_companion_settings(update: SettingsUpdate) -> Result<SettingsView, String> {
    let rules = save_companion(&CompanionUpdate {
        enabled: update.enabled,
        shells: update.shells.clone(),
        groups: update.groups,
    })
    .map_err(|error| error.to_string())?;
    let warnings = if update.apply_shells {
        apply_shell_selection(&update.shells, &rules)
    } else {
        Vec::new()
    };
    settings_view(warnings)
}

#[tauri::command]
fn open_readme() -> Result<(), String> {
    let url = "https://github.com/OumarouSandaSouley/Dev-Notify/blob/main/README.md";
    open_url(url)
}

fn open_url(url: &str) -> Result<(), String> {
    let mut command = if cfg!(windows) {
        let mut command = Command::new("cmd");
        command.args(["/C", "start", "", url]);
        command
    } else if cfg!(target_os = "macos") {
        let mut command = Command::new("open");
        command.arg(url);
        command
    } else {
        let mut command = Command::new("xdg-open");
        command.arg(url);
        command
    };
    command
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("Could not open the documentation: {error}"))
}

#[tauri::command]
fn history_location() -> Result<HistoryLocation, String> {
    let path = HistoryStore::default_db_path().map_err(|error| error.to_string())?;
    Ok(HistoryLocation {
        exists: path.exists(),
        path: path.to_string_lossy().into_owned(),
    })
}

fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        focus_window(&window);
    }
}

fn focus_window(window: &WebviewWindow) {
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
}

fn mascot_tray_image() -> Result<tauri::image::Image<'static>, Box<dyn std::error::Error>> {
    let mut decoder = png::Decoder::new(Cursor::new(include_bytes!("../icons/mascot.png")));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info()?;
    let output_size = reader
        .output_buffer_size()
        .ok_or("PNG dimensions exceed the supported size")?;
    let mut pixels = vec![0; output_size];
    let info = reader.next_frame(&mut pixels)?;
    let frame = &pixels[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => frame.to_vec(),
        png::ColorType::Rgb => frame
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|pixel| [pixel[0], pixel[1], pixel[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => frame
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|pixel| [pixel[0], pixel[0], pixel[0], pixel[1]])
            .collect(),
        png::ColorType::Grayscale => frame
            .iter()
            .flat_map(|pixel| [*pixel, *pixel, *pixel, 255])
            .collect(),
        png::ColorType::Indexed => return Err("PNG palette was not expanded".into()),
    };
    Ok(tauri::image::Image::new_owned(
        rgba,
        info.width,
        info.height,
    ))
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app);
        }))
        .invoke_handler(tauri::generate_handler![
            recent_executions,
            history_location,
            open_in_terminal,
            companion_settings,
            save_companion_settings,
            open_readme
        ])
        .setup(|app| {
            let open = MenuItem::with_id(app, "open", "Ouvrir DevNotify", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quitter", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &quit])?;
            let tray_image = mascot_tray_image()?;

            TrayIconBuilder::new()
                .icon(tray_image)
                .tooltip("DevNotify — historique local")
                .menu(&menu)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "open" => show_main_window(app),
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
                        show_main_window(tray.app_handle());
                    }
                })
                .build(app)?;

            if let Some(window) = app.get_webview_window("main") {
                let window_for_event = window.clone();
                window.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = window_for_event.hide();
                    }
                });
            }

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("failed to run DevNotify desktop app");
}
