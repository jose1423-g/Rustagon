use rustagon_core::{layout::Layout, services::*};
fn main() {
    let l = Layout::new(std::env::args().nth(1).unwrap());
    let mut s = l.settings();
    s.http_port = 8088;
    s.mysql_port = 3399;
    s.postgres_port = 5499;
    l.save_settings(&s).unwrap();
    let mut m = Manager::default();
    for svc in [Service::Php, Service::Nginx, Service::Mysql, Service::Postgres] {
        println!("start {svc:?}: {:?}", m.start(&l, svc));
    }
    let out = std::process::Command::new("curl").args(["-s", "-H", "Host: demo.test", "http://127.0.0.1:8088/ruta?x=1"]).output().unwrap();
    println!("HTTP: {}", String::from_utf8_lossy(&out.stdout));
    // Simula que la app se cerró mal: un gestor nuevo debe poder detener los huérfanos.
    std::mem::forget(m);
    let mut m = Manager::default();
    for svc in [Service::Nginx, Service::Php, Service::Mysql, Service::Postgres] {
        let r = m.stop(&l, svc);
        println!("stop {svc:?}: {r:?} sigue_vivo={}", m.running(&l, svc));
    }
}
