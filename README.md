Rustagon
Entorno local tipo Laragon (Nginx, PHP, MySQL, PostgreSQL, Composer y Node) con ventana en Tauri.

Compilar en Windows
Requisitos: Rust (https://rustup.rs) con las "C++ Build Tools" de Visual Studio, y WebView2 (ya viene en Windows 11).

cargo build --release -p rustagon
El resultado es target\release\rustagon.exe. Cópialo a una carpeta propia, por ejemplo C:\rustagon.

Alternativa sin instalar nada: sube el proyecto a un repositorio de GitHub y descarga el .exe desde la pestaña Actions (ya incluye el workflow).

Agregar los programas
Ábrelo una vez para que cree las carpetas y descomprime cada zip en su subcarpeta:

bin\nginx\nginx-X.Y.Z\nginx.exe https://nginx.org/en/download.html
bin\php\php-8.x\php-cgi.exe https://windows.php.net/download (Non Thread Safe, x64)
bin\mysql\mariadb-X.Y\bin\mysqld.exe https://mariadb.org/download
bin\composer\composer.phar + composer.bat https://getcomposer.org/download
bin\node\node-X\node.exe https://nodejs.org (opcional)
composer.bat contiene una línea: @php "%~dp0composer.phar" %\*

comandos para instalar y crear composer.phar y composer.bat
php -r "copy('https://getcomposer.org/installer', 'composer-setup.php');"
php composer-setup.php
php -r "unlink('composer-setup.php');"

ejecutar en powershell para crear el archivo composer.bat

$dir = "C:\Users\tu-user\Downloads\rustagon-windows\bin\composer"
New-Item -ItemType Directory -Force -Path $dir | Out-Null
"@echo off`r`nphp ""%~dp0composer.phar"" %\*" | Set-Content -Path (Join-Path $dir "composer.bat") -Encoding ASCII

PHP necesita el Visual C++ Redistributable.

Uso
Cada carpeta en www\ se sirve como carpeta.test (si tiene public\index.php, usa public). Nombres válidos: letras, números y guiones.
Proyecto nuevo: reinicia Nginx y pulsa "Registrar dominios .test" (pide administrador).
MySQL: usuario root sin contraseña, solo en 127.0.0.1.
Cerrar la ventana la deja en la bandeja. "Salir" (clic derecho en el icono) detiene los servicios.
Puertos y número de procesos PHP: settings.json (p. ej. {"http_port": 8080}).
Límites de esta versión
Sin HTTPS, instalador de versiones, Redis ni PostgreSQL.
Si la app se cierra a la fuerza, pueden quedar nginx.exe, php-cgi.exe o mysqld.exe abiertos; ciérralos desde el Administrador de tareas.
Cierra Laragon antes: usan los mismos puertos (80 y 3306).
