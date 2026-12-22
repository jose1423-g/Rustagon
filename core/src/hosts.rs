//! Mantiene un bloque propio dentro del archivo hosts sin tocar lo demás.
use std::fs;
use std::io;
use std::path::PathBuf;

const BEGIN: &str = "# >>> rustagon";
const END: &str = "# <<< rustagon";

pub fn path() -> PathBuf {
    if cfg!(windows) {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        PathBuf::from(root).join("System32\\drivers\\etc\\hosts")
    } else {
        PathBuf::from("/etc/hosts")
    }
}

pub fn render(current: &str, domains: &[String]) -> String {
    let eol = if current.contains("\r\n") || (current.is_empty() && cfg!(windows)) { "\r\n" } else { "\n" };
    let lines: Vec<&str> = current.lines().collect();
    let start = lines.iter().position(|l| l.trim() == BEGIN);
    let end = start.and_then(|s| lines[s..].iter().position(|l| l.trim() == END).map(|e| s + e));

    let mut out: Vec<String> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        match (start, end) {
            (Some(s), Some(e)) if i >= s && i <= e => continue,
            _ => out.push((*line).to_string()),
        }
    }
    if !domains.is_empty() {
        out.push(BEGIN.into());
        out.extend(domains.iter().map(|d| format!("127.0.0.1 {d}")));
        out.push(END.into());
    }
    let mut text = out.join(eol);
    if !text.is_empty() {
        text.push_str(eol);
    }
    text
}

pub fn is_synced(domains: &[String]) -> bool {
    let current = read().unwrap_or_default();
    render(&current, domains) == current
        || domains.iter().all(|d| {
            current.lines().any(|l| l.split('#').next().unwrap_or("").split_whitespace().any(|w| w == d))
        })
}

fn read() -> io::Result<String> {
    // El archivo hosts puede venir en ANSI; no abortamos por un acento en un comentario.
    fs::read(path()).map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// Requiere permisos de administrador.
pub fn sync(domains: &[String]) -> io::Result<()> {
    let bytes = fs::read(path())?;
    let current = String::from_utf8(bytes).map_err(|_| {
        io::Error::new(io::ErrorKind::InvalidData, "El archivo hosts no está en UTF-8; no se modificó")
    })?;
    let backup = path().with_extension("rustagon.bak");
    if !backup.exists() {
        fs::write(backup, &current)?;
    }
    fs::write(path(), render(&current, domains))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn respeta_lo_ajeno_y_es_idempotente() {
        let base = "127.0.0.1 localhost\r\n10.0.0.2 servidor\r\n";
        let d = vec!["a.test".to_string()];
        let once = render(base, &d);
        assert!(once.starts_with(base));
        assert_eq!(render(&once, &d), once);
        assert_eq!(render(&once, &[]), base);
    }

    #[test]
    fn marcador_sin_cierre_no_borra_nada() {
        let roto = "# >>> rustagon\n1.2.3.4 importante\n";
        assert!(render(roto, &[]).contains("1.2.3.4 importante"));
    }
}
