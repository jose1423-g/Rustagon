//! Arranque y parada de Nginx, PHP (FastCGI) y MySQL/MariaDB.
use crate::layout::{exe, slashes, Layout};
use crate::{config, hide_window, projects};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Service {
    Nginx,
    Php,
    Mysql,
}

#[derive(Default)]
pub struct Manager {
    nginx: Vec<Child>,
    php: Vec<Child>,
    mysql: Vec<Child>,
}

type Res<T = ()> = Result<T, String>;

fn ctx<T, E: std::fmt::Display>(r: Result<T, E>, what: &str) -> Res<T> {
    r.map_err(|e| format!("{what}: {e}"))
}

fn addr(port: u16) -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], port))
}

fn listening(port: u16) -> bool {
    TcpStream::connect_timeout(&addr(port), Duration::from_millis(200)).is_ok()
}

fn require_free(port: u16) -> Res {
    if listening(port) || TcpListener::bind(addr(port)).is_err() {
        return Err(format!("El puerto {port} ya está ocupado (¿Laragon, XAMPP, IIS u otro servicio?)"));
    }
    Ok(())
}

fn alive(children: &mut Vec<Child>) -> bool {
    children.retain_mut(|c| matches!(c.try_wait(), Ok(None)));
    !children.is_empty()
}

fn kill_all(children: &mut Vec<Child>) {
    for mut c in children.drain(..) {
        let _ = c.kill();
        let _ = c.wait();
    }
}

fn wait_exit(children: &mut Vec<Child>, limit: Duration) -> bool {
    let start = Instant::now();
    while alive(children) {
        if start.elapsed() > limit {
            return false;
        }
        sleep(Duration::from_millis(100));
    }
    true
}

/// Espera a que el puerto responda y que el proceso siga vivo.
fn wait_ready(children: &mut Vec<Child>, port: u16, name: &str) -> Res {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(20) {
        if !alive(children) {
            return Err(format!("{name} se cerró al arrancar; revisa los logs"));
        }
        if listening(port) {
            return Ok(());
        }
        sleep(Duration::from_millis(150));
    }
    kill_all(children);
    Err(format!("{name} no respondió en el puerto {port}; revisa los logs"))
}

fn spawn(cmd: &mut Command, log: &Path) -> Res<Child> {
    let out = ctx(OpenOptions::new().create(true).append(true).open(log), "No se pudo abrir el log")?;
    let err = ctx(out.try_clone(), "No se pudo abrir el log")?;
    hide_window(cmd);
    ctx(
        cmd.stdin(Stdio::null()).stdout(out).stderr(err).spawn(),
        &format!("No se pudo ejecutar {}", cmd.get_program().to_string_lossy()),
    )
}

/// Carpeta de la versión más nueva de `tool`, o la elegida.
fn pick(layout: &Layout, tool: &str, marker: &str, chosen: Option<&str>) -> Res<PathBuf> {
    let versions = layout.versions(tool, marker);
    let v = chosen
        .and_then(|c| versions.iter().find(|v| *v == c))
        .or_else(|| versions.first())
        .ok_or_else(|| format!("No hay ninguna versión en bin/{tool} (se busca {marker})"))?;
    Ok(layout.bin(tool).join(v))
}

pub fn php_marker() -> String { exe("php-cgi") }
pub fn nginx_marker() -> String { exe("nginx") }
pub fn mysql_marker() -> String { format!("bin/{}", exe("mysqld")) }

impl Manager {
    pub fn running(&mut self, s: Service) -> bool {
        alive(self.children(s))
    }

    fn children(&mut self, s: Service) -> &mut Vec<Child> {
        match s {
            Service::Nginx => &mut self.nginx,
            Service::Php => &mut self.php,
            Service::Mysql => &mut self.mysql,
        }
    }

    pub fn start(&mut self, layout: &Layout, s: Service) -> Res {
        if self.running(s) {
            return Ok(());
        }
        ctx(layout.ensure(), "No se pudieron crear las carpetas")?;
        match s {
            Service::Nginx => self.start_nginx(layout),
            Service::Php => self.start_php(layout),
            Service::Mysql => self.start_mysql(layout),
        }
    }

    pub fn stop(&mut self, layout: &Layout, s: Service) -> Res {
        if !self.running(s) {
            return Ok(());
        }
        match s {
            // Matar solo al proceso maestro dejaría vivos a los workers.
            Service::Nginx => {
                let dir = pick(layout, "nginx", &nginx_marker(), None)?;
                let mut cmd = nginx_cmd(layout, &dir);
                cmd.args(["-s", "stop"]);
                hide_window(&mut cmd);
                let out = ctx(cmd.output(), "No se pudo detener Nginx")?;
                if !wait_exit(&mut self.nginx, Duration::from_secs(5)) {
                    return Err(format!("Nginx no se detuvo: {}", String::from_utf8_lossy(&out.stderr).trim()));
                }
            }
            Service::Php => kill_all(&mut self.php),
            // Cierre ordenado para no corromper las tablas.
            Service::Mysql => {
                let dir = pick(layout, "mysql", &mysql_marker(), None)?;
                let port = format!("--port={}", layout.settings().mysql_port);
                let mut cmd = Command::new(dir.join("bin").join(exe("mysqladmin")));
                cmd.args(["--protocol=tcp", "--host=127.0.0.1", &port, "-u", "root", "shutdown"]);
                hide_window(&mut cmd);
                let _ = cmd.output();
                if !wait_exit(&mut self.mysql, Duration::from_secs(20)) {
                    return Err("MySQL no se detuvo (¿root tiene contraseña?). Ciérralo con mysqladmin -u root -p shutdown".into());
                }
            }
        }
        Ok(())
    }

    fn start_nginx(&mut self, layout: &Layout) -> Res {
        let s = layout.settings();
        require_free(s.http_port)?;
        let dir = pick(layout, "nginx", &nginx_marker(), None)?;
        let prefix = layout.data().join("nginx");
        for sub in ["conf", "logs", "temp"] {
            ctx(fs::create_dir_all(prefix.join(sub)), "No se pudo preparar Nginx")?;
        }
        let conf = config::nginx(layout, &s, &projects::scan(layout), &dir.join("conf/mime.types"));
        ctx(fs::write(prefix.join("conf/nginx.conf"), conf), "No se pudo escribir nginx.conf")?;
        let child = spawn(&mut nginx_cmd(layout, &dir), &layout.logs().join("nginx-error.log"))?;
        self.nginx.push(child);
        wait_ready(&mut self.nginx, s.http_port, "Nginx")
    }

    fn start_php(&mut self, layout: &Layout) -> Res {
        let s = layout.settings();
        let dir = pick(layout, "php", &php_marker(), s.php_version.as_deref())?;
        ctx(ensure_php_ini(&dir), "No se pudo crear php.ini")?;
        // En Windows php-cgi atiende una petición a la vez: se levantan varios.
        let ports: Vec<u16> = (0..s.php_workers.max(1)).map(|i| s.php_port + i).collect();
        for &p in &ports {
            require_free(p)?;
        }
        for &p in &ports {
            let mut cmd = Command::new(dir.join(php_marker()));
            cmd.args(["-b", &format!("127.0.0.1:{p}")])
                .current_dir(&dir)
                // Sin esto php-cgi se cierra solo tras 500 peticiones.
                .env("PHP_FCGI_MAX_REQUESTS", "0");
            if dir.join("php.ini").is_file() {
                cmd.arg("-c").arg(dir.join("php.ini"));
            }
            match spawn(&mut cmd, &layout.logs().join("php.log")) {
                Ok(c) => self.php.push(c),
                Err(e) => {
                    kill_all(&mut self.php);
                    return Err(e);
                }
            }
        }
        for &p in &ports {
            wait_ready(&mut self.php, p, "PHP")?;
        }
        Ok(())
    }

    fn start_mysql(&mut self, layout: &Layout) -> Res {
        let s = layout.settings();
        require_free(s.mysql_port)?;
        let dir = pick(layout, "mysql", &mysql_marker(), None)?;
        let version = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
        // Una carpeta de datos por versión: no son intercambiables.
        let datadir = layout.data().join(&version);
        let ini = layout.data().join(format!("{version}.ini"));
        ctx(fs::write(&ini, config::mysql(layout, &s, &dir, &datadir)), "No se pudo escribir my.ini")?;
        let defaults = format!("--defaults-file={}", slashes(&ini));

        if !datadir.join("mysql").is_dir() {
            ctx(fs::create_dir_all(&datadir), "No se pudo crear la carpeta de datos")?;
            let installer = dir.join("bin").join(exe("mariadb-install-db"));
            let mut cmd = if installer.is_file() {
                let mut c = Command::new(installer);
                c.arg(format!("--datadir={}", slashes(&datadir)));
                // Fuera de Windows el instalador no deja root sin contraseña por defecto.
                if cfg!(not(windows)) {
                    c.arg("--auth-root-authentication-method=normal");
                }
                c
            } else {
                let mut c = Command::new(dir.join(mysql_marker()));
                c.arg(&defaults).arg("--initialize-insecure");
                c
            };
            hide_window(&mut cmd);
            let out = ctx(cmd.output(), "No se pudo inicializar la base de datos")?;
            if !out.status.success() {
                return Err(format!(
                    "Falló la inicialización de MySQL: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                ));
            }
        }

        let mut cmd = Command::new(dir.join(mysql_marker()));
        cmd.arg(&defaults);
        if cfg!(windows) {
            cmd.arg("--console");
        }
        self.mysql.push(spawn(&mut cmd, &layout.logs().join("mysql-error.log"))?);
        wait_ready(&mut self.mysql, s.mysql_port, "MySQL")
    }
}

/// El zip de PHP para Windows no trae php.ini: sin él faltan las extensiones que pide Laravel.
fn ensure_php_ini(dir: &Path) -> std::io::Result<()> {
    let (ini, base) = (dir.join("php.ini"), dir.join("php.ini-development"));
    if ini.exists() || !base.is_file() {
        return Ok(());
    }
    let mut text = fs::read_to_string(base)?;
    text.push_str(&format!("\n; Añadido por Rustagon\nextension_dir=\"{}\"\n", slashes(&dir.join("ext"))));
    for name in ["curl", "fileinfo", "gd", "intl", "mbstring", "exif", "mysqli", "openssl", "pdo_mysql", "pdo_sqlite", "zip"] {
        // Solo las que existen como DLL (algunas vienen integradas según la versión).
        if dir.join("ext").join(format!("php_{name}.dll")).is_file() {
            text.push_str(&format!("extension={name}\n"));
        }
    }
    fs::write(ini, text)
}

fn nginx_cmd(layout: &Layout, dir: &Path) -> Command {
    let prefix = layout.data().join("nginx");
    let mut cmd = Command::new(dir.join(nginx_marker()));
    cmd.arg("-p").arg(format!("{}/", slashes(&prefix))).args(["-c", "conf/nginx.conf"]).current_dir(&prefix);
    cmd
}
