param([string]$OutputFile="Gudini-update.exe",[switch]$Portable)
$ErrorActionPreference='Stop'
$edition=if($Portable){'/define:PORTABLE'}else{'/define:INSTALLED'}
Set-Location $PSScriptRoot
if ((Get-FileHash .\core\mihomo.zip).Hash -ne 'EF7DD4DFD66A3C0F89325B6A69A946CA0962F5419C2E35DF70D64647CDE5DC6A') { throw 'Unexpected Mihomo archive' }
if ((Get-FileHash .\core\YamlDotNet.dll).Hash -ne '9172F0758ED76963E0EDE3B5CA9A1FB5B82F64C7E7A92CB3A6DE39EFA933A668') { throw 'Unexpected YamlDotNet assembly' }
$fx="$env:windir\Microsoft.NET\Framework64\v4.0.30319"
& "$fx\csc.exe" /nologo /target:winexe /platform:x64 /optimize+ /codepage:65001 $edition "/out:$OutputFile" /reference:Microsoft.CSharp.dll /reference:System.IO.Compression.dll /reference:System.Windows.Forms.dll /reference:System.Drawing.dll /win32icon:Gudini.ico /reference:core\YamlDotNet.dll /resource:core\YamlDotNet.dll,YamlDotNet.dll /resource:core\mihomo.zip,mihomo.zip /resource:core\LICENSE-mihomo.txt,LICENSE-mihomo.txt /resource:core\LICENSE-YamlDotNet.txt,LICENSE-YamlDotNet.txt /resource:Main.xaml /resource:flags.bin /reference:System.Web.Extensions.dll /reference:System.Web.dll /reference:"$fx\WPF\PresentationFramework.dll" /reference:"$fx\WPF\PresentationCore.dll" /reference:"$fx\WPF\WindowsBase.dll" /reference:System.Xaml.dll /reference:System.Security.dll /reference:System.ServiceProcess.dll App.cs Extensions.cs Diagnostics.cs Servers.cs Profiles.cs Library.cs Tunnel.cs Tray.cs Settings.cs Appearance.cs ServerCards.cs Network.cs Behavior.cs Misc.cs Rules.cs Updates.cs UpdateWorker.cs AutoNetwork.cs AppPicker.cs RuleDialog.cs Protocols.cs ImportNodes.cs VpnPing.cs
if ($LASTEXITCODE) {throw "Compilation failed"}









