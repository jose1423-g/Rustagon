//! Genera nginx.conf y my.ini. Se regeneran en cada arranque.
use crate::layout::{slashes, Layout, Settings};
use crate::projects::Project;
use std::path::Path;

fn server(port: u16, names: &str, root: &Path, default: bool) -> String {
    let flag = if default { " default_server" } else { "" };
    format!(
        r#"
    server {{
        listen 127.0.0.1:{port}{flag};
        server_name {names};
        root "{root}";
        index index.php index.html;
        autoindex on;

        location / {{
            try_files $uri $uri/ /index.php?$query_string;
        }}

        location ~ \.php$ {{
            try_files $uri =404;
            fastcgi_pass php;
            fastcgi_index index.php;
            # Laravel manda cookies y cabeceras Link largas; con los valores por defecto da 502.
            fastcgi_buffer_size 64k;
            fastcgi_buffers 16 32k;
            fastcgi_busy_buffers_size 96k;
            fastcgi_read_timeout 300s;
            fastcgi_param SCRIPT_FILENAME $document_root$fastcgi_script_name;
            fastcgi_param SCRIPT_NAME     $fastcgi_script_name;
            fastcgi_param DOCUMENT_ROOT   $document_root;
            fastcgi_param QUERY_STRING    $query_string;
            fastcgi_param REQUEST_METHOD  $request_method;
            fastcgi_param CONTENT_TYPE    $content_type;
            fastcgi_param CONTENT_LENGTH  $content_length;
            fastcgi_param REQUEST_URI     $request_uri;
            fastcgi_param SERVER_PROTOCOL $server_protocol;
            fastcgi_param SERVER_NAME     $host;
            fastcgi_param SERVER_PORT     $server_port;
            fastcgi_param REMOTE_ADDR     $remote_addr;
            fastcgi_param REDIRECT_STATUS 200;
            fastcgi_param HTTP_PROXY      "";
        }}
    }}
"#,
        root = slashes(root)
    )
}

pub fn nginx(layout: &Layout, s: &Settings, projects: &[Project], mime_types: &Path) -> String {
    let upstream: String = (0..s.php_workers.max(1))
        .map(|i| format!("        server 127.0.0.1:{};\n", s.php_port + i))
        .collect();
    let mut servers = server(s.http_port, "localhost", &layout.www(), true);
    for p in projects {
        // El comodín cubre subdominios: cliente.proyecto.test
        let names = format!("{d} *.{d}", d = p.domain);
        servers += &server(s.http_port, &names, &p.docroot, false);
    }
    format!(
        r#"daemon off;
worker_processes 1;
error_log "{logs}/nginx-error.log";
pid "{data}/nginx/nginx.pid";

events {{ worker_connections 1024; }}

http {{
    include "{mime}";
    default_type application/octet-stream;
    access_log "{logs}/nginx-access.log";
    client_max_body_size 128m;
    server_names_hash_bucket_size 128;

    upstream php {{
        least_conn;
{upstream}    }}
{servers}}}
"#,
        logs = slashes(&layout.logs()),
        data = slashes(&layout.data()),
        mime = slashes(mime_types),
    )
}

pub fn mysql(layout: &Layout, s: &Settings, basedir: &Path, datadir: &Path) -> String {
    format!(
        "[mysqld]\nbasedir=\"{}\"\ndatadir=\"{}\"\nport={}\nbind-address=127.0.0.1\nlog-error=\"{}/mysql-error.log\"\ncharacter-set-server=utf8mb4\n",
        slashes(basedir),
        slashes(datadir),
        s.mysql_port,
        slashes(&layout.logs()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_server_por_proyecto_y_un_upstream_por_worker() {
        let l = Layout::new("C:\\rg");
        let p = vec![Project { name: "a".into(), domain: "a.test".into(), docroot: "C:\\rg\\www\\a".into() }];
        let c = nginx(&l, &Settings::default(), &p, Path::new("C:\\n\\conf\\mime.types"));
        assert_eq!(c.matches("server {").count(), 2);
        assert_eq!(c.matches("server 127.0.0.1:91").count(), 4);
        assert!(!c.contains('\\') || !c.contains("C:\\"));
        assert_eq!(c.matches('{').count(), c.matches('}').count());
    }
}
