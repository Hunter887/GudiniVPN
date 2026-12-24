$ErrorActionPreference='Stop'
Set-Location $PSScriptRoot
$release=Join-Path $PSScriptRoot 'release\Gudini-1.8.3-Windows-x64'
$payload=Join-Path $PSScriptRoot 'packaging\payload'
$work=Join-Path $PSScriptRoot ('packaging\portable-'+[guid]::NewGuid().ToString('N'))
$portable=Join-Path $work 'Gudini-1.8.3-Portable'
New-Item -ItemType Directory -Force -Path $release,$payload,"$portable\core\fonts" | Out-Null
& .\build-update.ps1 -OutputFile "$payload\Gudini.exe"
& .\build-update.ps1 -Portable -OutputFile "$portable\Gudini.exe"
Copy-Item -LiteralPath .\README.txt -Destination $portable
Copy-Item -Path .\core\sing-box.exe,.\core\xray.exe,.\core\libcronet.dll,.\core\LICENSE,.\core\LICENSE-Xray.txt,.\core\LICENSE-flags.txt,.\core\LICENSE-Manrope.txt -Destination "$portable\core"
Copy-Item -Path .\core\fonts\Manrope-*.ttf -Destination "$portable\core\fonts"
Compress-Archive -LiteralPath $portable -DestinationPath "$release\Gudini-1.8.3-Portable-x64.zip" -Force
$compiler=Join-Path $PSScriptRoot 'packaging\compiler\ISCC.exe'
if(!(Test-Path -LiteralPath $compiler)){$compiler=(Get-Command ISCC.exe -ErrorAction Stop).Source}
& $compiler /Qp .\packaging\Gudini.iss
if($LASTEXITCODE){throw "Installer build failed"}
Get-ChildItem -LiteralPath $release | Select-Object Name,Length
