# Descarga las versiones de versions.json, las verifica y arma la carpeta stage\
$ErrorActionPreference = 'Stop'
$root  = Split-Path $PSScriptRoot -Parent
$stage = Join-Path $root 'stage'
$cache = Join-Path $root 'downloads'
$curl  = if ($env:RG_CURL) { $env:RG_CURL } else { 'curl.exe' }
Remove-Item $stage -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $stage, $cache | Out-Null

function Get-File([string[]]$Urls, [string]$Out) {
    foreach ($u in $Urls) {
        Write-Host "Descargando $u"
        & $curl -fsSL --retry 3 -A 'Mozilla/5.0 rustagon-build' -o $Out $u
        if ($LASTEXITCODE -eq 0) { return }
    }
    throw "No se pudo descargar: $($Urls -join ', ')"
}

function Find-Sha256($Urls, [string]$Name) {
    $tmp = Join-Path $cache 'sums.txt'
    foreach ($u in $Urls) {
        & $curl -fsSL -A 'Mozilla/5.0 rustagon-build' -o $tmp $u
        if ($LASTEXITCODE -ne 0) { continue }
        $lines = @(Get-Content $tmp)
        $line = $lines | Where-Object { $_ -match "[\s\*]$([regex]::Escape($Name))\s*$" } | Select-Object -First 1
        # Archivos .sha256 que solo traen el hash
        if (-not $line -and $u -match '\.sha256(sum)?$') { $line = $lines | Select-Object -First 1 }
        if ($line -match '\b[0-9a-fA-F]{64}\b') { return $Matches[0] }
    }
    throw "No encontré el SHA256 de $Name"
}

foreach ($item in (Get-Content (Join-Path $root 'versions.json') -Raw | ConvertFrom-Json)) {
    if ($item.package) { continue }  # se instala con Composer más abajo
    $name = ($item.urls[0] -split '/')[-1]
    # Con prefijo: dos versiones de Composer se llaman igual.
    $file = Join-Path $cache "$($item.folder)-$name"
    Get-File $item.urls $file

    if ($item.md5) {
        if ((Get-FileHash $file -Algorithm MD5).Hash -ne $item.md5) { throw "MD5 incorrecto: $name" }
    } elseif ($item.sums) {
        if ((Get-FileHash $file -Algorithm SHA256).Hash -ne (Find-Sha256 $item.sums $name)) { throw "SHA256 incorrecto: $name" }
    } else {
        Write-Host "Aviso: $name se descarga por HTTPS sin checksum publicado"
    }

    $bin = Join-Path $stage "bin/$($item.tool)"
    New-Item -ItemType Directory -Force $bin | Out-Null
    if ($item.file) {
        $dest = Join-Path $bin $item.folder
        New-Item -ItemType Directory -Force $dest | Out-Null
        Copy-Item $file (Join-Path $dest $item.file)
        Set-Content (Join-Path $dest 'composer.bat') '@php "%~dp0composer.phar" %*' -Encoding ascii
        continue
    }
    $tmp = Join-Path $cache "x-$($item.folder)"
    Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
    Expand-Archive $file $tmp
    # Si el zip trae una sola carpeta raíz, se usa su contenido.
    $children = @(Get-ChildItem $tmp -Force)
    $src = if ($children.Count -eq 1 -and $children[0].PSIsContainer) { $children[0].FullName } else { $tmp }
    Move-Item $src (Join-Path $bin $item.folder)
    Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
}

# Quitar lo que no hace falta para desarrollar (reduce mucho el instalador).
$junk = 'bin/pgsql/*/pgAdmin 4', 'bin/pgsql/*/StackBuilder', 'bin/pgsql/*/doc', 'bin/pgsql/*/symbols',
        'bin/mysql/*/docs', 'bin/mysql/*/mysql-test'
foreach ($j in $junk) { Get-Item (Join-Path $stage $j) -ErrorAction SilentlyContinue | Remove-Item -Recurse -Force }
Get-ChildItem $stage -Recurse -Filter '*.pdb' | Remove-Item -Force

New-Item -ItemType Directory -Force (Join-Path $stage 'www'), (Join-Path $stage 'redist') | Out-Null
Copy-Item (Join-Path $root 'versions.json') $stage

# Instalador de Laravel (comando `laravel new`), usando el PHP y Composer recién descargados.
$laravel = (Get-Content (Join-Path $root 'versions.json') -Raw | ConvertFrom-Json) | Where-Object { $_.tool -eq 'laravel' }
$phpDirs = @(Get-ChildItem (Join-Path $stage 'bin/php') -Directory | Sort-Object Name)
$newest = $phpDirs[-1].FullName
$php = if ($env:RG_PHP) { $env:RG_PHP } else { Join-Path $newest 'php.exe' }
$flags = @()
if (-not $env:RG_PHP) {
    $flags += '-d', "extension_dir=$(Join-Path $newest 'ext')"
    foreach ($e in 'curl', 'fileinfo', 'mbstring', 'openssl', 'zip') { $flags += '-d', "extension=$e" }
}
$composer = @(Get-ChildItem (Join-Path $stage 'bin/composer') -Directory | Sort-Object { [version]($_.Name -replace '^composer-', '') })[-1].FullName
$composer = Join-Path $composer 'composer.phar'
$dir = Join-Path $stage 'bin/laravel'
New-Item -ItemType Directory -Force $dir | Out-Null
Set-Content (Join-Path $dir 'composer.json') '{}' -Encoding ascii
# Resolver para el PHP más viejo incluido, así funciona con cualquiera del selector.
$oldest = $phpDirs[0].Name -replace '^php-', ''
& $php @flags $composer config platform.php $oldest "--working-dir=$dir"
if ($LASTEXITCODE -ne 0) { throw 'Composer no pudo configurar Laravel' }
& $php @flags $composer require "$($laravel.package):$($laravel.version)" "--working-dir=$dir" --no-interaction --no-progress
if ($LASTEXITCODE -ne 0) { throw 'No se pudo instalar el instalador de Laravel' }
Set-Content (Join-Path $dir 'laravel.bat') '@php "%~dp0vendor\laravel\installer\bin\laravel" %*' -Encoding ascii

# PHP y MySQL necesitan el runtime de Visual C++.
$vc = Join-Path $stage 'redist/vc_redist.x64.exe'
Get-File @('https://aka.ms/vs/17/release/vc_redist.x64.exe') $vc
if ($IsWindows -ne $false) {
    $sig = Get-AuthenticodeSignature $vc
    if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch 'Microsoft') { throw 'Firma inválida en vc_redist' }
}
