param(
    [ValidatePattern('^[0-9]+\.[0-9]+\.[0-9]+$')] [string]$Version = "2.0.0",
    [switch]$SkipBuild,
    [switch]$SkipInstaller
)

$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

function Invoke-Checked {
    param(
        [Parameter(Mandatory = $true)][string]$FilePath,
        [string[]]$Arguments = @()
    )
    & $FilePath @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "Команда завершилась с кодом ${LASTEXITCODE}: $FilePath $($Arguments -join ' ')"
    }
}

function Get-Sha256Lower {
    param([Parameter(Mandatory = $true)][string]$Path)
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

if (-not $SkipBuild) {
    Write-Host "==> Проверка и сборка UI (ui/)" -ForegroundColor Cyan
    Invoke-Checked -FilePath 'npm' -Arguments @('--prefix', 'ui', 'run', 'check')
    Invoke-Checked -FilePath 'npm' -Arguments @('--prefix', 'ui', 'run', 'build')

    Write-Host "==> Релизная сборка Rust Workspace" -ForegroundColor Cyan
    Invoke-Checked -FilePath 'cargo' -Arguments @('build', '--release', '--workspace', '--locked')
}

$gudiniExe = Join-Path $PSScriptRoot 'target\release\Gudini.exe'
$serviceExe = Join-Path $PSScriptRoot 'target\release\gudini-service.exe'
$flagsBin = Join-Path $PSScriptRoot 'flags.bin'
$coreDir = Join-Path $PSScriptRoot 'core'

foreach ($required in @($gudiniExe, $serviceExe, $flagsBin)) {
    if (-not (Test-Path -LiteralPath $required)) {
        throw "Не найден обязательный файл: $required"
    }
}

if (-not (Test-Path -LiteralPath $coreDir)) {
    throw "Не найдена директория core/: $coreDir"
}

$manifestPath = Join-Path $coreDir 'manifest.json'
$pins = Join-Path $PSScriptRoot 'packaging\core-manifest.json'
$entries = Get-Content -LiteralPath $pins -Raw | ConvertFrom-Json
$files = @{'sing-box'='sing-box.exe'; 'xray'='xray.exe'; 'mihomo'='mihomo.exe'; 'lib-cronet'='libcronet.dll'}
if ($entries.Count -ne $files.Count) { throw 'Incomplete core manifest' }
foreach ($kind in $files.Keys) {
    $pin = @($entries | Where-Object kind -eq $kind)
    $path = Join-Path $coreDir $files[$kind]
    if ($pin.Count -ne 1 -or (Get-Sha256Lower $path) -ne $pin[0].sha256) {
        throw "Invalid or missing core: $kind"
    }
}
Copy-Item -LiteralPath $pins -Destination $manifestPath -Force

$releaseDir = Join-Path $PSScriptRoot "release\Gudini-$Version-Windows-x64"
$payloadDir = Join-Path $PSScriptRoot 'packaging\payload'
$payloadCoreDir = Join-Path $payloadDir 'core'

if (Test-Path -LiteralPath $payloadDir) {
    Remove-Item -LiteralPath $payloadDir -Recurse -Force
}
New-Item -ItemType Directory -Force -Path $releaseDir, $payloadCoreDir | Out-Null

Write-Host "==> Копирование артефактов в packaging/payload/" -ForegroundColor Cyan
Copy-Item -LiteralPath $gudiniExe -Destination (Join-Path $payloadDir 'Gudini.exe') -Force
Copy-Item -LiteralPath $serviceExe -Destination (Join-Path $payloadDir 'gudini-service.exe') -Force
foreach ($file in @($files.Values) + @('manifest.json','fonts')) {
    Copy-Item -LiteralPath (Join-Path $coreDir $file) -Destination $payloadCoreDir -Recurse -Force
}
Copy-Item -Path (Join-Path $coreDir 'LICENSE*') -Destination $payloadCoreDir -Force
$coreZip = Join-Path $releaseDir "Gudini-$Version-core-x64.zip"
Compress-Archive -LiteralPath $payloadCoreDir -DestinationPath $coreZip -Force

$workDir = Join-Path $PSScriptRoot ('packaging\portable-' + [guid]::NewGuid().ToString('N'))
$portableDir = Join-Path $workDir "Gudini-$Version-Portable"
$portableCoreDir = Join-Path $portableDir 'core'
$portableDataDir = Join-Path $portableDir 'Data'
$portableZip = Join-Path $releaseDir "Gudini-$Version-Portable-x64.zip"

try {
    Write-Host "==> Сборка Portable ZIP" -ForegroundColor Cyan
    New-Item -ItemType Directory -Force -Path $portableCoreDir, $portableDataDir | Out-Null
    Copy-Item -LiteralPath $gudiniExe -Destination (Join-Path $portableDir 'Gudini.exe') -Force
    Copy-Item -LiteralPath $serviceExe -Destination (Join-Path $portableDir 'gudini-service.exe') -Force
    Copy-Item -LiteralPath $flagsBin -Destination (Join-Path $portableDir 'flags.bin') -Force
    Copy-Item -Path (Join-Path $payloadCoreDir '*') -Destination $portableCoreDir -Recurse -Force
    New-Item -ItemType File -Path (Join-Path $portableDataDir '.keep') -Force | Out-Null

    if (Test-Path -LiteralPath $portableZip) {
        Remove-Item -LiteralPath $portableZip -Force
    }
    Compress-Archive -LiteralPath $portableDir -DestinationPath $portableZip -Force
} finally {
    if (Test-Path -LiteralPath $workDir) {
        Remove-Item -LiteralPath $workDir -Recurse -Force
    }
}

if (-not $SkipInstaller) {
    Write-Host "==> Сборка установщика Inno Setup" -ForegroundColor Cyan
    $compiler = Join-Path $PSScriptRoot 'packaging\compiler\ISCC.exe'
    if (-not (Test-Path -LiteralPath $compiler)) {
        $compiler = Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'
    }
    if (-not (Test-Path -LiteralPath $compiler)) {
        $compiler = (Get-Command ISCC.exe -ErrorAction Stop).Source
    }
    Invoke-Checked -FilePath $compiler -Arguments @('/Qp', "/DMyAppVersion=$Version", '.\packaging\Gudini.iss')
}

Write-Host "==> Генерация SHA256SUMS.txt" -ForegroundColor Cyan
$sumsPath = Join-Path $releaseDir 'SHA256SUMS.txt'
$files = @(Get-Item -LiteralPath $portableZip, $coreZip)
if (-not $SkipInstaller) { $files += Get-Item -LiteralPath (Join-Path $releaseDir 'setup.exe') }
$lines = foreach ($f in $files) {
    "{0} *{1}" -f (Get-Sha256Lower -Path $f.FullName), $f.Name
}
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
[System.IO.File]::WriteAllLines($sumsPath, $lines, $utf8NoBom)

Write-Host "==> Готово: $releaseDir" -ForegroundColor Green
Get-ChildItem -LiteralPath $releaseDir | Select-Object Name, Length
