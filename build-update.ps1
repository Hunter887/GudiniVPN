param([string]$OutputFile="Gudini-update.exe",[switch]$Portable)
$ErrorActionPreference='Stop'
$edition=if($Portable){'/define:PORTABLE'}else{'/define:INSTALLED'}
Set-Location $PSScriptRoot
$fx="$env:windir\Microsoft.NET\Framework64\v4.0.30319"
& "$fx\csc.exe" /nologo /target:winexe /platform:x64 /optimize+ /codepage:65001 $edition "/out:$OutputFile" /reference:Microsoft.CSharp.dll /reference:System.IO.Compression.dll /reference:System.Windows.Forms.dll /reference:System.Drawing.dll /win32icon:Gudini.ico /resource:Main.xaml /resource:flags.bin /reference:System.Web.Extensions.dll /reference:System.Web.dll /reference:"$fx\WPF\PresentationFramework.dll" /reference:"$fx\WPF\PresentationCore.dll" /reference:"$fx\WPF\WindowsBase.dll" /reference:System.Xaml.dll /reference:System.Security.dll /reference:System.ServiceProcess.dll App.cs Extensions.cs Diagnostics.cs Servers.cs Profiles.cs Library.cs Tunnel.cs Tray.cs Settings.cs Appearance.cs ServerCards.cs Network.cs Behavior.cs Misc.cs Rules.cs Updates.cs UpdateWorker.cs AutoNetwork.cs AppPicker.cs RuleDialog.cs
if ($LASTEXITCODE) {throw "Compilation failed"}









