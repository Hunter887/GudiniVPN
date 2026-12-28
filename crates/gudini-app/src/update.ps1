# Windows PowerShell 5.1. Only the Rust backend supplies these values.
$env:PSModulePath = [IO.Path]::Combine($PSHOME, 'Modules')
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$work = (Get-Location).Path
$exe = $env:GUDINI_TARGET
$root = Split-Path -LiteralPath $exe
$version = $env:GUDINI_VERSION
$portable = $env:GUDINI_KIND -eq 'portable'
$package = if ($portable) { 'update.zip' } else { 'setup.exe' }
$path = Join-Path $work $package
$stage = Join-Path $root ('.gudini-' + [guid]::NewGuid().ToString('N'))
$backup = Join-Path $stage 'backup'
$files = @('flags.bin','gudini-service.exe','core\libcronet.dll','core\sing-box.exe','core\xray.exe','core\mihomo.exe','core\manifest.json')
$optional = @('core\LICENSE','core\LICENSE-flags.txt','core\LICENSE-Manrope.txt','core\LICENSE-mihomo.txt','core\LICENSE-Xray.txt','core\LICENSE-YamlDotNet.txt')
$optional += @(400,600,700,800 | ForEach-Object { "core\fonts\Manrope-$_.ttf" })
$keepBackup = $false
$ready = $false
$restart = $false
function Confirm-Package {
    if ((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $env:GUDINI_HASH) { throw 'SHA-256 не совпадает.' }
}
function Clear-Stage {
    if (!$portable -or $keepBackup -or !(Test-Path -LiteralPath $stage)) { return }
    if ((Split-Path -LiteralPath $stage) -ne $root -or [IO.Path]::GetFileName($stage) -notmatch '^\.gudini-[a-f0-9]{32}$') { return }
    foreach ($base in @($backup,$stage)) {
        foreach ($name in $files) { $item = Join-Path $base $name; if ([IO.File]::Exists($item)) { [IO.File]::Delete($item) } }
        foreach ($dir in @('core\fonts','core','')) {
            $folder = if ($dir) { Join-Path $base $dir } else { $base }
            if ([IO.Directory]::Exists($folder)) { [IO.Directory]::Delete($folder) }
        }
    }
}
try {
    $parent = Get-Process -Id ([int]$env:GUDINI_PARENT)
    $null = $parent.Handle
    Confirm-Package
    if ($portable) {
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $zip = [IO.Compression.ZipFile]::OpenRead($path)
        try {
            $entries = @{}
            foreach ($entry in $zip.Entries) { $entries[$entry.FullName.Replace('/','\')] = $entry }
            $prefix = "Gudini-$version-Portable\"
            $files += @($optional | Where-Object { $entries.ContainsKey($prefix + $_) })
            $files += 'Gudini.exe'
            foreach ($dir in @('core','core\fonts')) {
                $folder = Join-Path $root $dir
                if ((Test-Path -LiteralPath $folder) -and ((Get-Item -LiteralPath $folder).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
                    throw 'Для папки со ссылками требуется ручное обновление.'
                }
            }
            foreach ($name in $files) {
                $entry = $entries[$prefix + $name]
                if (!$entry -or $entry.Length -gt 300MB) { throw "Некорректный архив. Проверьте $name" }
                $new = Join-Path $stage $name
                $null = [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($new))
                [IO.Compression.ZipFileExtensions]::ExtractToFile($entry,$new)
            }
        } finally { $zip.Dispose() }
    }
    [Console]::WriteLine('READY')
    $ready = $true
    if (!$parent.WaitForExit(120000)) { throw 'Закройте приложение и повторите обновление.' }
    $restart = $true
    if (!$portable) {
        Confirm-Package
        $installer = Start-Process -FilePath $path -Verb RunAs -ArgumentList "/SILENT /NORESTART /NORESTARTAPPLICATIONS /DIR=""$root""" -PassThru -Wait
        if ($installer.ExitCode -ne 0) { throw "Установщик завершился с кодом $($installer.ExitCode)." }
    } else {
        $done = [Collections.Generic.Stack[string]]::new()
        try {
            foreach ($name in $files) {
                $target = Join-Path $root $name
                $old = Join-Path $backup $name
                $new = Join-Path $stage $name
                $null = [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($target))
                $null = [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($old))
                if ([IO.File]::Exists($target)) { [IO.File]::Replace($new,$target,$old) }
                else { [IO.File]::Move($new,$target) }
                $done.Push($name)
            }
        } catch {
            foreach ($name in $done) {
                $target = Join-Path $root $name
                $old = Join-Path $backup $name
                try {
                    if ([IO.File]::Exists($old)) { [IO.File]::Copy($old,$target,$true) }
                    else { [IO.File]::Delete($target) }
                } catch { $keepBackup = $true }
            }
            if ($keepBackup) { $restart = $false; throw "Не удалось восстановить все файлы. Резервная копия в $backup" }
            throw 'Не удалось заменить файлы. Предыдущая версия восстановлена. Закройте другие копии Gudini.'
        }
    }
} catch {
    if (!$ready) { [Console]::WriteLine($_.Exception.Message) }
    else {
        Add-Type -AssemblyName System.Windows.Forms
        $null = [Windows.Forms.MessageBox]::Show("Обновление не завершено. " + $_.Exception.Message,'Gudini')
    }
} finally {
    try { Clear-Stage } catch {}
    try { [IO.File]::Delete($path) } catch {}
    if ($restart) { Start-Process -FilePath $exe -WorkingDirectory $root -WindowStyle Normal }
    Set-Location -LiteralPath $root
    [Environment]::CurrentDirectory = $root
    if ([IO.Path]::GetFileName($work) -match '^Gudini-update-[a-f0-9-]{36}$') { try { [IO.Directory]::Delete($work) } catch {} }
}
