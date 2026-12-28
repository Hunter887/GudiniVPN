param(
    [ValidatePattern('^[0-9]+\.[0-9]+\.[0-9]+$')] [string]$Version = "2.0.3",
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
    # Pin Microsoft's offline x64 bundle. Never run the download on the build host.
    $vcHash = '7ACA0477C32519E54D888102ECF02495C8C05F83D61858A73BF75958DDC29835'
    $vcUrl = "https://download.visualstudio.microsoft.com/download/pr/c5d455ba-0384-409f-a5c4-c8faba4b0205/$vcHash/VC_redist.x64.exe"
    $vcFile = Join-Path $payloadDir 'VC_redist.x64.exe'
    Invoke-WebRequest -Uri $vcUrl -OutFile $vcFile -UseBasicParsing
    if ((Get-Sha256Lower $vcFile) -ne $vcHash) { throw 'VC_redist.x64.exe SHA-256 mismatch' }
    $signature = Get-AuthenticodeSignature -LiteralPath $vcFile
    if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch '^CN=Microsoft Corporation,') {
        throw 'Invalid Microsoft signature on VC_redist.x64.exe'
    }

    # Read the service PE linker version. Local and hosted MSVC toolsets can differ.
    $pe = [IO.File]::ReadAllBytes($serviceExe)
    $header = [BitConverter]::ToInt32($pe, 0x3c)
    if ([BitConverter]::ToUInt32($pe, $header) -ne 0x4550 -or
        [BitConverter]::ToUInt16($pe, $header + 4) -ne 0x8664) { throw 'Expected an x64 PE service' }
    $vcMinor = $pe[$header + 27]
    $bundle = (Get-Item -LiteralPath $vcFile).VersionInfo
    if ($pe[$header + 26] -ne 14 -or $vcMinor -lt 10 -or $bundle.FileMajorPart -ne 14 -or $vcMinor -gt $bundle.FileMinorPart) {
        throw 'Check VC++ runtime requirements and update the pinned Redistributable'
    }
    # Keep the online installer below the legacy updater's 256 MiB limit.
    $edge = 'https://msedge.sf.dl.delivery.mp.microsoft.com/filestreamingservice/files'
    $webPackages = @(
        @{Name='setup'; File='MicrosoftEdgeWebview2Setup.exe'; Id='63f5c9e2-3ccf-47c3-88cc-36a62477a1c5'; Hash='63E5BF691A7EF836950A28AB98DCA63A0572BDADABE15A69588E61CF7F1812A1'},
        @{Name='setup-offline'; File='MicrosoftEdgeWebView2RuntimeInstallerX64.exe'; Id='dce095bb-66f3-4fd6-b0f0-fe4592ee7bc4'; Hash='3676000D661EF2532B384D985C4E508862F3F7C0426A9E7C66895C28D9F0C8AC'}
    )
    Write-Host "==> Сборка установщиков Inno Setup" -ForegroundColor Cyan
    $compiler = Join-Path $PSScriptRoot 'packaging\compiler\ISCC.exe'
    if (-not (Test-Path -LiteralPath $compiler)) {
        $compiler = Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'
    }
    if (-not (Test-Path -LiteralPath $compiler)) {
        $compiler = (Get-Command ISCC.exe -ErrorAction Stop).Source
    }
    foreach ($pkg in $webPackages) {
        $path = Join-Path $payloadDir $pkg.File
        $url = "$edge/$($pkg.Id)/$($pkg.File)"
        Invoke-Checked -FilePath 'curl.exe' -Arguments @('--proto','=https','--proto-redir','=https',
            '-fsSL','--retry','3','--output',$path,$url)
        if ((Get-Sha256Lower $path) -ne $pkg.Hash) { throw "Invalid SHA-256: $($pkg.File)" }
        $signature = Get-AuthenticodeSignature -LiteralPath $path
        if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch '^CN=Microsoft Corporation,') {
            throw "Invalid Microsoft signature: $($pkg.File)"
        }
        Invoke-Checked -FilePath $compiler -Arguments @('/Qp', "/DMyAppVersion=$Version",
            "/DVCMinor=$vcMinor", "/DVCHash=$vcHash", "/DBundleMinor=$($bundle.FileMinorPart)",
            "/DBundleBuild=$($bundle.FileBuildPart)", "/DWebFile=$($pkg.File)", "/DWebHash=$($pkg.Hash)",
            "/DSetupName=$($pkg.Name)", '.\packaging\Gudini.iss')
    }
}

Write-Host "==> Генерация SHA256SUMS.txt" -ForegroundColor Cyan
$sumsPath = Join-Path $releaseDir 'SHA256SUMS.txt'
$files = @(Get-Item -LiteralPath $portableZip, $coreZip)
if (-not $SkipInstaller) {
    foreach ($pkg in $webPackages) { $files += Get-Item -LiteralPath (Join-Path $releaseDir "$($pkg.Name).exe") }
}
$lines = foreach ($f in $files) {
    "{0} *{1}" -f (Get-Sha256Lower -Path $f.FullName), $f.Name
}
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
[System.IO.File]::WriteAllLines($sumsPath, $lines, $utf8NoBom)

Write-Host "==> Готово: $releaseDir" -ForegroundColor Green
Get-ChildItem -LiteralPath $releaseDir | Select-Object Name, Length
