use crate::layout::Layout;
use serde::Serialize;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Project {
    pub name: String,
    pub domain: String,
    pub docroot: PathBuf,
}

/// Solo letras, números y guiones: el nombre termina en el archivo hosts y en nginx.conf.
pub fn is_valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 63
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

pub fn scan(layout: &Layout) -> Vec<Project> {
    let mut out: Vec<Project> = fs::read_dir(layout.www())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            if !is_valid_name(&name) {
                return None;
            }
            let public = e.path().join("public");
            let docroot = if public.join("index.php").is_file() { public } else { e.path() };
            Some(Project { domain: format!("{}.test", name.to_ascii_lowercase()), name, docroot })
        })
        .collect();
    out.sort_by(|a, b| a.domain.cmp(&b.domain));
    out.dedup_by(|a, b| a.domain == b.domain);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detecta_laravel_y_descarta_nombres_invalidos() {
        let dir = std::env::temp_dir().join(format!("rg-proj-{}", std::process::id()));
        let l = Layout::new(&dir);
        fs::create_dir_all(l.www().join("Barber/public")).unwrap();
        fs::write(l.www().join("Barber/public/index.php"), "").unwrap();
        fs::create_dir_all(l.www().join("mal nombre")).unwrap();
        fs::create_dir_all(l.www().join("x;y")).unwrap();
        let p = scan(&l);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].domain, "barber.test");
        assert!(p[0].docroot.ends_with("Barber/public"));
        fs::remove_dir_all(dir).unwrap();
    }
}
