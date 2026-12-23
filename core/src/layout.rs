//! Estructura de carpetas, igual que Laragon: todo vive junto al ejecutable.
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub php_version: Option<String>,
    pub node_version: Option<String>,
    pub composer_version: Option<String>,
    pub http_port: u16,
    pub mysql_port: u16,
    pub postgres_port: u16,
    pub php_port: u16,
    pub php_workers: u16,
}

impl Default for Settings {
    fn default() -> Self {
        Self { php_version: None, node_version: None, composer_version: None, http_port: 80, mysql_port: 3306, postgres_port: 5432, php_port: 9100, php_workers: 4 }
    }
}

#[derive(Debug, Clone)]
pub struct Layout {
    pub root: PathBuf,
}

impl Layout {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn www(&self) -> PathBuf { self.root.join("www") }
    pub fn bin(&self, tool: &str) -> PathBuf { self.root.join("bin").join(tool) }
    pub fn data(&self) -> PathBuf { self.root.join("data") }
    pub fn logs(&self) -> PathBuf { self.root.join("logs") }

    pub fn ensure(&self) -> io::Result<()> {
        for dir in ["www", "bin/nginx", "bin/php", "bin/mysql", "bin/pgsql", "bin/composer", "bin/laravel", "bin/node", "data", "logs"] {
            fs::create_dir_all(self.root.join(dir))?;
        }
        Ok(())
    }

    pub fn settings(&self) -> Settings {
        fs::read_to_string(self.root.join("settings.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_settings(&self, s: &Settings) -> io::Result<()> {
        fs::write(self.root.join("settings.json"), serde_json::to_string_pretty(s)?)
    }

    /// Subcarpetas de bin/<tool> que contienen `marker`, de la más nueva a la más vieja.
    pub fn versions(&self, tool: &str, marker: &str) -> Vec<String> {
        let mut found: Vec<String> = fs::read_dir(self.bin(tool))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().join(marker).is_file())
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        found.sort_by(|a, b| version_key(b).cmp(&version_key(a)).then_with(|| b.cmp(a)));
        found
    }
}

fn version_key(name: &str) -> Vec<u32> {
    name.split(|c: char| !c.is_ascii_digit())
        .filter_map(|p| p.parse().ok())
        .collect()
}

/// Nombre de ejecutable según el sistema.
pub fn exe(name: &str) -> String {
    if cfg!(windows) { format!("{name}.exe") } else { name.to_string() }
}

/// Ruta con diagonales normales: nginx y MySQL interpretan mal las invertidas.
pub fn slashes(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordena_versiones_por_numero() {
        let dir = std::env::temp_dir().join(format!("rg-ver-{}", std::process::id()));
        let l = Layout::new(&dir);
        for v in ["php-8.9.1", "php-8.10.0", "php-7.4.33"] {
            fs::create_dir_all(l.bin("php").join(v)).unwrap();
            fs::write(l.bin("php").join(v).join("x"), "").unwrap();
        }
        assert_eq!(l.versions("php", "x"), ["php-8.10.0", "php-8.9.1", "php-7.4.33"]);
        fs::remove_dir_all(dir).unwrap();
    }
}
