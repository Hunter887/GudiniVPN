# Run as administrator on a disposable Windows VM or a GitHub-hosted runner only.
param([Parameter(Mandatory)][string]$Folder)
$ErrorActionPreference = 'Stop'
$directory = Join-Path $env:ProgramFiles 'Gudini'
$data = Join-Path $env:LOCALAPPDATA 'LumaVPN'
if ((Test-Path $directory) -or (Test-Path $data) -or
    (Get-Service GudiniVpnService -ErrorAction SilentlyContinue) -or
    (Get-Process Gudini -ErrorAction SilentlyContinue)) {
    throw 'Use an isolated Windows machine without Gudini or existing user data.'
}
$sums = Get-Content -LiteralPath (Join-Path $Folder 'SHA256SUMS.txt')
foreach ($file in 'setup-offline.exe','setup.exe') {
    $path = (Resolve-Path -LiteralPath (Join-Path $Folder $file)).Path
    if ($sums -notcontains "$((Get-FileHash -LiteralPath $path).Hash) *$file") {
        throw "Invalid checksum: $file"
    }
}
New-Item -ItemType Directory -Path $data | Out-Null
Set-Content -LiteralPath (Join-Path $data 'settings.json') -Value '{"ToTray":false,"Network":{"Tun":false,"Proxy":false,"AutoNetwork":false}}' -Encoding ascii
foreach ($file in 'setup-offline.exe','setup.exe') {
    $path = (Resolve-Path -LiteralPath (Join-Path $Folder $file)).Path
    $arguments = '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /LOG="' + $env:TEMP + '\' + $file + '.log"'
    $installer = Start-Process -FilePath $path -ArgumentList $arguments -PassThru -Wait -WindowStyle Hidden
    if ($installer.ExitCode) { throw "$file failed: $($installer.ExitCode)" }
    $service = Get-Service GudiniVpnService
    $service.WaitForStatus('Running', [TimeSpan]::FromSeconds(30))
    foreach ($name in 'sing-box.exe','mihomo.exe','xray.exe','libcronet.dll','manifest.json') {
        if (!(Test-Path "$directory\core\$name")) { throw "Missing $name" }
    }
    $app = Start-Process -FilePath "$directory\Gudini.exe" -WorkingDirectory $directory -WindowStyle Hidden -PassThru
    $deadline = (Get-Date).AddSeconds(45)
    do {
        Start-Sleep -Milliseconds 500
        $app.Refresh()
        if ($app.HasExited) { throw "GUI exited: $($app.ExitCode)" }
        $browser = Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='msedgewebview2.exe'"
        if ((Get-Date) -ge $deadline) { throw 'No Gudini window or WebView2 process' }
    } until ($browser -and $app.MainWindowHandle -and $app.Responding)
    if (!$app.CloseMainWindow() -or !$app.WaitForExit(15000)) { throw 'GUI did not close normally' }
    Write-Output "PASS $file (service, files, GUI, WebView2, clean exit)"
}
$service.Stop()
$service.WaitForStatus('Stopped', [TimeSpan]::FromSeconds(30))
