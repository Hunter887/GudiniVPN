param(
    [string]$Version = "2.0.0",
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
    Invoke-Checked -FilePath 'cargo' -Arguments @('build', '--release', '--workspace')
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
if (Test-Path -LiteralPath $manifestPath) {
    Write-Host "==> Верификация ядер по core/manifest.json" -ForegroundColor Cyan
    $entries = Get-Content -LiteralPath $manifestPath -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($entries -isnot [System.Array]) {
        $entries = @($entries)
    }
    $kindToFile = @{
        'sing-box'   = 'sing-box.exe'
        'xray'       = 'xray.exe'
        'mihomo'     = 'mihomo.exe'
        'lib-cronet' = 'libcronet.dll'
    }
    foreach ($entry in $entries) {
        $fileName = $kindToFile[$entry.kind]
        if (-not $fileName) {
            throw "Неизвестный тип ядра в core/manifest.json: $($entry.kind)"
        }
        $filePath = Join-Path $coreDir $fileName
        if (-not (Test-Path -LiteralPath $filePath)) {
            throw "Отсутствует файл ядра, указанный в manifest.json: $filePath"
        }
        $expected = ([string]$entry.sha256).Trim().ToLowerInvariant()
        $actual = Get-Sha256Lower -Path $filePath
        if ($actual -ne $expected) {
            throw "Не совпал SHA-256 для $fileName (ожидалось $expected, получено $actual)"
        }
    }
} else {
    Write-Host "==> Генерация core/manifest.json из локальной папки core/" -ForegroundColor Cyan
    $requiredCores = @(
        @{ Kind = 'sing-box'; File = 'sing-box.exe'; Version = 'unknown'; Url = 'https://github.com/SagerNet/sing-box/releases' },
        @{ Kind = 'xray';     File = 'xray.exe';     Version = 'unknown'; Url = 'https://github.com/XTLS/Xray-core/releases' },
        @{ Kind = 'mihomo';   File = 'mihomo.exe';   Version = 'unknown'; Url = 'https://github.com/MetaCubeX/mihomo/releases' }
    )
    $manifest = New-Object System.Collections.Generic.List[object]
    foreach ($item in $requiredCores) {
        $filePath = Join-Path $coreDir $item.File
        if (-not (Test-Path -LiteralPath $filePath)) {
            throw "Отсутствует обязательное ядро для релиза: $filePath"
        }
        $manifest.Add([ordered]@{
            kind         = $item.Kind
            version      = $item.Version
            sha256       = (Get-Sha256Lower -Path $filePath)
            download_url = $item.Url
        })
    }
    $libCronet = Join-Path $coreDir 'libcronet.dll'
    if (Test-Path -LiteralPath $libCronet) {
        $manifest.Add([ordered]@{
            kind         = 'lib-cronet'
            version      = 'unknown'
            sha256       = (Get-Sha256Lower -Path $libCronet)
            download_url = 'https://github.com/SagerNet/sing-box/releases'
        })
    }
    $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllText($manifestPath, ($manifest | ConvertTo-Json -Depth 4), $utf8NoBom)
}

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
Copy-Item -Path (Join-Path $coreDir '*') -Destination $payloadCoreDir -Recurse -Force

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
    Copy-Item -Path (Join-Path $coreDir '*') -Destination $portableCoreDir -Recurse -Force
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
        $compiler = (Get-Command ISCC.exe -ErrorAction Stop).Source
    }
    Invoke-Checked -FilePath $compiler -Arguments @('/Qp', "/DMyAppVersion=$Version", '.\packaging\Gudini.iss')
}

Write-Host "==> Генерация SHA256SUMS.txt" -ForegroundColor Cyan
$sumsPath = Join-Path $releaseDir 'SHA256SUMS.txt'
$files = Get-ChildItem -LiteralPath $releaseDir -File | Where-Object { $_.Name -ne 'SHA256SUMS.txt' } | Sort-Object Name
$lines = foreach ($f in $files) {
    "{0} *{1}" -f (Get-Sha256Lower -Path $f.FullName), $f.Name
}
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
[System.IO.File]::WriteAllLines($sumsPath, $lines, $utf8NoBom)

Write-Host "==> Готово: $releaseDir" -ForegroundColor Green
Get-ChildItem -LiteralPath $releaseDir | Select-Object Name, Length
