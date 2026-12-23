//! Comandos disponibles en cualquier terminal. current\<programa> apunta a la versión activa,
//! así el PATH no cambia al cambiar de versión.
use crate::layout::{exe, Layout};
use crate::{hide_window, services};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

fn link(target: &Path, link: &Path) -> io::Result<()> {
    if let Ok(meta) = fs::symlink_metadata(link) {
        if fs::canonicalize(link).ok() == fs::canonicalize(target).ok() {
            return Ok(());
        }
        // Se borra el enlace, nunca su contenido.
        #[cfg(windows)]
        {
            let _ = meta;
            fs::remove_dir(link)?;
        }
        #[cfg(not(windows))]
        {
            if !meta.file_type().is_symlink() {
                return Err(io::Error::other("current/ contiene una carpeta real"));
            }
            fs::remove_file(link)?;
        }
    }
    #[cfg(not(windows))]
    return std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    {
        // Una unión (junction) no necesita permisos de administrador.
        let mut cmd = Command::new("cmd");
        cmd.args(["/C", "mklink", "/J"]).arg(link).arg(target);
        hide_window(&mut cmd);
        let ok = cmd.output()?.status.success();
        if ok { Ok(()) } else { Err(io::Error::other(format!("No se pudo enlazar {}", link.display()))) }
    }
}

/// Actualiza los enlaces a las versiones activas.
pub fn link_current(layout: &Layout) -> io::Result<()> {
    let current = layout.root.join("current");
    fs::create_dir_all(&current)?;
    let s = layout.settings();
    let tools = [
        ("php", services::php_marker(), s.php_version),
        ("node", exe("node"), s.node_version),
        ("composer", "composer.phar".to_string(), s.composer_version),
        ("mysql", services::mysql_marker(), None),
        ("pgsql", services::postgres_marker(), None),
    ];
    for (tool, marker, chosen) in tools {
        let versions = layout.versions(tool, &marker);
        let version = chosen
            .as_ref()
            .filter(|v| versions.contains(v))
            .or_else(|| versions.first());
        if let Some(v) = version {
            let dir = layout.bin(tool).join(v);
            if tool == "php" {
                services::ensure_php_ini(&dir)?;
            }
            link(&dir, &current.join(tool))?;
        }
    }
    Ok(())
}

pub fn path_entries(layout: &Layout) -> Vec<PathBuf> {
    let current = layout.root.join("current");
    vec![
        current.join("php"),
        current.join("node"),
        current.join("composer"),
        layout.bin("laravel"),
        current.join("mysql").join("bin"),
        current.join("pgsql").join("bin"),
    ]
}

/// Pone (o quita) las carpetas al principio del PATH del usuario.
pub const PATH_SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
$key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
# Sin expandir, para no alterar entradas como %USERPROFILE% que ya existan.
$old = [string]$key.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
$mine = $env:RG_ROOT.TrimEnd('\') + '\'
$rest = @($old -split ';' | Where-Object { $_ -and -not $_.StartsWith($mine, 'OrdinalIgnoreCase') })
$new = (@($env:RG_ENTRIES -split ';' | Where-Object { $_ }) + $rest) -join ';'
if ($new -ne $old) {
    $key.SetValue('Path', $new, 'ExpandString')
    # Avisa a Windows de que cambiaron las variables de entorno.
    [Environment]::SetEnvironmentVariable('RUSTAGON_HOME', $env:RG_ROOT, 'User')
}
"#;

pub fn set_user_path(layout: &Layout, enabled: bool) -> io::Result<()> {
    if cfg!(not(windows)) {
        return Ok(());
    }
    let entries = if enabled { path_entries(layout) } else { Vec::new() };
    let joined = std::env::join_paths(entries).map_err(io::Error::other)?;
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", PATH_SCRIPT])
        .env("RG_ROOT", &layout.root)
        .env("RG_ENTRIES", joined);
    hide_window(&mut cmd);
    if cmd.status()?.success() { Ok(()) } else { Err(io::Error::other("No se pudo actualizar el PATH")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(windows))]
    #[test]
    fn current_sigue_a_la_version_elegida() {
        let l = Layout::new(std::env::temp_dir().join(format!("rg-cur-{}", std::process::id())));
        for v in ["php-8.3.1", "php-8.4.1"] {
            fs::create_dir_all(l.bin("php").join(v)).unwrap();
            fs::write(l.bin("php").join(v).join(services::php_marker()), v).unwrap();
        }
        let marker = l.root.join("current/php").join(services::php_marker());
        link_current(&l).unwrap();
        assert_eq!(fs::read_to_string(&marker).unwrap(), "php-8.4.1");
        let mut s = l.settings();
        s.php_version = Some("php-8.3.1".into());
        l.save_settings(&s).unwrap();
        link_current(&l).unwrap();
        assert_eq!(fs::read_to_string(&marker).unwrap(), "php-8.3.1");
        assert!(l.bin("php").join("php-8.4.1").join(services::php_marker()).is_file());
        fs::remove_dir_all(l.root).unwrap();
    }
}
