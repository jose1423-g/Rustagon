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

/// Convierte el nombre de la carpeta en un nombre de dominio: "Mi_Proyecto" -> "mi-proyecto".
pub fn slug(name: &str) -> Option<String> {
    // nginx interpretaría `$` y `"` dentro de la ruta.
    if name.starts_with('.') || name.contains(['$', '"']) {
        return None;
    }
    let dashed: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect();
    let slug = dashed.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    (!slug.is_empty() && slug.len() <= 63).then_some(slug)
}

pub fn scan(layout: &Layout) -> Vec<Project> {
    let mut out: Vec<Project> = fs::read_dir(layout.www())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let domain = format!("{}.test", slug(&name)?);
            let public = e.path().join("public");
            let docroot = if public.join("index.php").is_file() { public } else { e.path() };
            Some(Project { domain, name, docroot })
        })
        .collect();
    out.sort_by(|a, b| a.domain.cmp(&b.domain).then_with(|| a.name.cmp(&b.name)));
    out.dedup_by(|a, b| a.domain == b.domain);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detecta_laravel_y_normaliza_nombres() {
        let dir = std::env::temp_dir().join(format!("rg-proj-{}", std::process::id()));
        let l = Layout::new(&dir);
        fs::create_dir_all(l.www().join("Barber/public")).unwrap();
        fs::write(l.www().join("Barber/public/index.php"), "").unwrap();
        fs::create_dir_all(l.www().join("mi_app v2")).unwrap();
        fs::create_dir_all(l.www().join("x$y")).unwrap();
        let p = scan(&l);
        assert_eq!(p.len(), 2);
        assert_eq!(p[1].domain, "mi-app-v2.test");
        assert_eq!(p[0].domain, "barber.test");
        assert!(p[0].docroot.ends_with("Barber/public"));
        fs::remove_dir_all(dir).unwrap();
    }
}
