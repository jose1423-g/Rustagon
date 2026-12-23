#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

use rustagon_core::layout::Layout;
use rustagon_core::projects::{self, Project};
use rustagon_core::services::{self, Manager as Services, Service};
use rustagon_core::{dns, global, hide_window, hosts};
use std::net::ToSocketAddrs;
use serde::Serialize;
use std::process::Command;
use std::sync::Mutex;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, State, WindowEvent};

struct App {
    layout: Layout,
    services: Mutex<Services>,
    dns_ok: bool,
}

#[derive(Serialize)]
struct Status {
    root: String,
    nginx: bool,
    php: bool,
    mysql: bool,
    postgres: bool,
    nginx_versions: Vec<String>,
    php_versions: Vec<String>,
    mysql_versions: Vec<String>,
    postgres_versions: Vec<String>,
    php_version: Option<String>,
    node_versions: Vec<String>,
    node_version: Option<String>,
    composer_versions: Vec<String>,
    composer_version: Option<String>,
    projects: Vec<Project>,
    http_port: u16,
    hosts_synced: bool,
    dns_ok: bool,
    domains_work: bool,
}

/// La versión elegida si sigue instalada; si no, la más nueva.
fn active(chosen: Option<String>, versions: &[String]) -> Option<String> {
    chosen.filter(|v| versions.contains(v)).or_else(|| versions.first().cloned())
}

/// PHP (FastCGI) solo lo usa Nginx, así que arranca y se detiene con él.
fn set_service(m: &mut Services, layout: &Layout, service: Service, on: bool) -> Result<(), String> {
    match (service, on) {
        (Service::Nginx, true) => {
            let php = m.start(layout, Service::Php);
            m.start(layout, Service::Nginx)?;
            php
        }
        (Service::Nginx, false) => {
            m.stop(layout, Service::Nginx)?;
            m.stop(layout, Service::Php)
        }
        (s, true) => m.start(layout, s),
        (s, false) => m.stop(layout, s),
    }
}

fn resolves_test() -> bool {
    ("comprobar.rustagon.test", 80)
        .to_socket_addrs()
        .is_ok_and(|mut a| a.any(|a| a.ip().is_loopback()))
}

/// Solo en una instalación: enlaces "current" y PATH del usuario.
fn make_global(layout: &Layout) {
    if layout.root.join("versions.json").is_file() {
        let _ = global::link_current(layout);
        let layout = layout.clone();
        std::thread::spawn(move || global::set_user_path(&layout, true));
    }
}

const ALL: [Service; 4] = [Service::Php, Service::Nginx, Service::Mysql, Service::Postgres];

fn domains(layout: &Layout) -> Vec<String> {
    projects::scan(layout).into_iter().map(|p| p.domain).collect()
}

fn start_all_services(app: &App) -> Result<(), String> {
    let mut m = app.services.lock().map_err(|e| e.to_string())?;
    let errors: Vec<String> = ALL.iter().filter_map(|&s| m.start(&app.layout, s).err()).collect();
    if errors.is_empty() { Ok(()) } else { Err(errors.join("\n")) }
}

fn stop_all_services(app: &App) -> Result<(), String> {
    let mut m = app.services.lock().map_err(|e| e.to_string())?;
    let errors: Vec<String> = ALL.iter().filter_map(|&s| m.stop(&app.layout, s).err()).collect();
    if errors.is_empty() { Ok(()) } else { Err(errors.join("\n")) }
}

// Los comandos son `async` para no congelar la ventana mientras arrancan los servicios.

#[tauri::command(async)]
fn status(app: State<'_, App>) -> Result<Status, String> {
    let l = &app.layout;
    let s = l.settings();
    // Si hay un arranque en curso, esta consulta espera a que termine.
    let mut m = app.services.lock().map_err(|e| e.to_string())?;
    // Si falla, se reintenta en la siguiente consulta.
    let _ = m.reload_nginx(l);
    let php_versions = l.versions("php", &services::php_marker());
    let node_versions = l.versions("node", &rustagon_core::layout::exe("node"));
    let composer_versions = l.versions("composer", "composer.phar");
    Ok(Status {
        root: l.root.display().to_string(),
        nginx: m.running(l, Service::Nginx),
        php: m.running(l, Service::Php),
        mysql: m.running(l, Service::Mysql),
        postgres: m.running(l, Service::Postgres),
        postgres_versions: l.versions("pgsql", &services::postgres_marker()),
        nginx_versions: l.versions("nginx", &services::nginx_marker()),
        mysql_versions: l.versions("mysql", &services::mysql_marker()),
        php_version: active(s.php_version, &php_versions),
        node_version: active(s.node_version, &node_versions),
        composer_version: active(s.composer_version, &composer_versions),
        php_versions,
        node_versions,
        composer_versions,
        projects: projects::scan(l),
        http_port: s.http_port,
        hosts_synced: hosts::is_synced(&domains(l)),
        dns_ok: app.dns_ok,
        domains_work: app.dns_ok && resolves_test(),
    })
}

#[tauri::command(async)]
fn toggle(app: State<'_, App>, service: Service, on: bool) -> Result<(), String> {
    let mut m = app.services.lock().map_err(|e| e.to_string())?;
    set_service(&mut m, &app.layout, service, on)
}

#[tauri::command(async)]
fn start_all(app: State<'_, App>) -> Result<(), String> {
    start_all_services(&app)
}

#[tauri::command(async)]
fn stop_all(app: State<'_, App>) -> Result<(), String> {
    stop_all_services(&app)
}

#[tauri::command(async)]
fn set_version(app: State<'_, App>, tool: String, version: String) -> Result<(), String> {
    let mut m = app.services.lock().map_err(|e| e.to_string())?;
    let mut s = app.layout.settings();
    match tool.as_str() {
        "php" => s.php_version = Some(version),
        "node" => s.node_version = Some(version),
        "composer" => s.composer_version = Some(version),
        _ => return Err("Programa desconocido".into()),
    }
    app.layout.save_settings(&s).map_err(|e| e.to_string())?;
    // Las terminales ven el cambio al instante a través de current\.
    global::link_current(&app.layout).map_err(|e| e.to_string())?;
    if tool == "php" && m.running(&app.layout, Service::Nginx) {
        m.stop(&app.layout, Service::Php)?;
        m.start(&app.layout, Service::Php)?;
    }
    Ok(())
}

/// Relanza este mismo ejecutable con permisos de administrador solo para tocar hosts.
#[tauri::command(async)]
fn apply_hosts(app: State<'_, App>) -> Result<(), String> {
    if cfg!(not(windows)) {
        return hosts::sync(&domains(&app.layout)).map_err(|e| e.to_string());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let script = format!(
        "$ErrorActionPreference='Stop'; $p = Start-Process -FilePath '{}' -ArgumentList '--sync-hosts' -Verb RunAs -Wait -PassThru; exit $p.ExitCode",
        exe.display().to_string().replace('\'', "''")
    );
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
    hide_window(&mut cmd);
    let ok = cmd.status().map_err(|e| e.to_string())?.success();
    if ok { Ok(()) } else { Err("No se actualizó el archivo hosts (permiso denegado o bloqueado por el antivirus)".into()) }
}

/// Hace que Windows pregunte a Rustagon por los dominios .test (pide administrador).
#[tauri::command(async)]
fn enable_domains() -> Result<(), String> {
    let inner = "Get-DnsClientNrptRule | Where-Object { $_.Namespace -contains ''.test'' } | Remove-DnsClientNrptRule -Force; Add-DnsClientNrptRule -Namespace ''.test'' -NameServers ''127.0.0.1''; Clear-DnsClientCache";
    let script = format!(
        "$ErrorActionPreference='Stop'; $p = Start-Process powershell -ArgumentList '-NoProfile','-Command','\"{inner}\"' -Verb RunAs -Wait -PassThru; exit $p.ExitCode"
    );
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
    hide_window(&mut cmd);
    let ok = cmd.status().map_err(|e| e.to_string())?.success();
    if ok { Ok(()) } else { Err("No se activaron los dominios .test (permiso denegado)".into()) }
}

#[tauri::command(async)]
fn read_log(app: State<'_, App>, name: String) -> Result<String, String> {
    let file = match name.as_str() {
        "nginx" => "nginx-error.log",
        "access" => "nginx-access.log",
        "php" => "php.log",
        "mysql" => "mysql-error.log",
        "postgres" => "postgres.log",
        _ => return Err("Log desconocido".into()),
    };
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(app.layout.logs().join(file)) else {
        return Ok(String::new());
    };
    let len = f.metadata().map_err(|e| e.to_string())?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(16 * 1024))).map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

#[tauri::command(async)]
fn open_project(app: State<'_, App>, name: String) -> Result<(), String> {
    let p = projects::scan(&app.layout).into_iter().find(|p| p.name == name).ok_or("No existe el proyecto")?;
    let port = app.layout.settings().http_port;
    let suffix = if port == 80 { String::new() } else { format!(":{port}") };
    open::that(format!("http://{}{suffix}", p.domain)).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn open_www(app: State<'_, App>) -> Result<(), String> {
    open::that(app.layout.www()).map_err(|e| e.to_string())
}

/// Terminal con PHP, Composer, Node y MySQL en el PATH.
#[tauri::command(async)]
fn terminal(app: State<'_, App>) -> Result<(), String> {
    let l = &app.layout;
    global::link_current(l).map_err(|e| e.to_string())?;
    let mut dirs = global::path_entries(l);
    dirs.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()));
    let path = std::env::join_paths(dirs).map_err(|e| e.to_string())?;

    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.arg("/K");
        c
    } else {
        Command::new("x-terminal-emulator")
    };
    cmd.env("PATH", path).current_dir(l.www());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
        cmd.creation_flags(CREATE_NEW_CONSOLE);
    }
    cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
}

fn show(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn root() -> std::path::PathBuf {
    std::env::var_os("RUSTAGON_ROOT")
        .map(Into::into)
        .or_else(|| std::env::current_exe().ok()?.parent().map(Into::into))
        .unwrap_or_else(|| ".".into())
}

fn main() {
    let layout = Layout::new(root());
    // Modo elevado: actualiza hosts y termina, sin abrir ventana.
    if std::env::args().any(|a| a == "--sync-hosts") {
        std::process::exit(match hosts::sync(&domains(&layout)) {
            Ok(()) => 0,
            Err(_) => 1,
        });
    }
    // El desinstalador quita las carpetas del PATH.
    if std::env::args().any(|a| a == "--unpath") {
        std::process::exit(global::set_user_path(&layout, false).is_err() as i32);
    }
    // Lo usa el desinstalador para soltar los archivos antes de borrarlos.
    if std::env::args().any(|a| a == "--stop") {
        let mut m = Services::default();
        let failed = ALL.iter().filter(|&&s| m.stop(&layout, s).is_err()).count();
        std::process::exit(failed as i32);
    }
    let _ = layout.ensure();

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show(app)))
        .setup(move |app| {
            // Aquí ya es seguro que somos la única instancia abierta.
            make_global(&layout);
            let dns_ok = dns::serve("127.0.0.1:53").is_ok();
            app.manage(App { layout, services: Mutex::default(), dns_ok });
            let item = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
            let menu = Menu::with_items(
                app,
                &[
                    &item("show", "Abrir Rustagon")?,
                    &item("start", "Iniciar todo")?,
                    &item("stop", "Detener todo")?,
                    &item("quit", "Salir")?,
                ],
            )?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().cloned().ok_or("sin icono")?)
                .tooltip("Rustagon")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| {
                    let app = app.clone();
                    let id = event.id().as_ref().to_string();
                    if id == "show" {
                        return show(&app);
                    }
                    std::thread::spawn(move || {
                        let state = app.state::<App>();
                        let result = match id.as_str() {
                            "start" => start_all_services(&state),
                            _ => stop_all_services(&state),
                        };
                        // Si algo falla, se muestra la ventana; no salimos dejando MySQL abierto.
                        match (id.as_str(), result) {
                            ("quit", Ok(())) => app.exit(0),
                            (_, Err(_)) => show(&app),
                            _ => {}
                        }
                    });
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                        show(tray.app_handle());
                    }
                })
                .build(app)?;
            Ok(())
        })
        // Cerrar la ventana la manda a la bandeja; se sale desde el menú del icono.
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            status, toggle, start_all, stop_all, set_version, apply_hosts, enable_domains, read_log, open_project, open_www, terminal
        ])
        .run(tauri::generate_context!())
        .expect("error al iniciar Rustagon");
}
