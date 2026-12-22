//! Localiza y cierra procesos de los servicios, aunque los haya dejado una sesión anterior.
//! Solo toca ejecutables que viven dentro de bin/ de Rustagon.
use std::path::Path;
use sysinfo::{Process, ProcessesToUpdate, System};

fn normalize(p: &Path) -> String {
    let p = p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let s = p.to_string_lossy().replace('\\', "/");
    if cfg!(windows) { s.trim_start_matches("//?/").to_lowercase() } else { s }
}

fn matches(p: &Process, dir: &str, name: &str) -> bool {
    // Los hilos de Linux también aparecen en la lista: se ignoran.
    p.thread_kind().is_none()
        && p.exe().is_some_and(|exe| {
            exe.file_stem().is_some_and(|s| s.eq_ignore_ascii_case(name))
                && normalize(exe).starts_with(dir)
        })
}

fn snapshot() -> System {
    let mut sys = System::new();
    sys.refresh_processes(ProcessesToUpdate::All, true);
    sys
}

pub fn any(dir: &Path, name: &str) -> bool {
    let dir = format!("{}/", normalize(dir));
    snapshot().processes().values().any(|p| matches(p, &dir, name))
}

/// Cierra a la fuerza. Devuelve false si alguno sigue vivo (p. ej. se abrió como administrador).
pub fn kill(dir: &Path, name: &str) -> bool {
    let dir_s = format!("{}/", normalize(dir));
    for _ in 0..20 {
        let sys = snapshot();
        let found: Vec<&Process> = sys.processes().values().filter(|p| matches(p, &dir_s, name)).collect();
        if found.is_empty() {
            return true;
        }
        for p in found {
            p.kill();
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
    !any(dir, name)
}
