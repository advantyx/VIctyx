# Builds VIctyx.exe (the launcher) into the repository root from launcher\*.cs and launcher\*.xaml. With -Payload
# (a release's archive, from tools\release\package.ps1) it becomes the setup that installs that release.
# Needs nothing beyond Windows: it uses Visual Studio's compiler when present, else the one in .NET Framework 4.
param([string]$Out, [string]$Payload, [string]$Version = '0.1.0', [string]$Name = 'development build')

$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$root = Split-Path -Parent $here
if (-not $Out) { $Out = Join-Path $root 'VIctyx.exe' }

$csc = $null
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
if (Test-Path $vswhere) {
    $vs = & $vswhere -latest -products * -property installationPath 2>$null | Select-Object -First 1
    if ($vs) {
        $try = Join-Path $vs 'MSBuild\Current\Bin\Roslyn\csc.exe'
        if (Test-Path $try) { $csc = $try }
    }
}
$fw = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319'
if (-not (Test-Path $fw)) { $fw = Join-Path $env:WINDIR 'Microsoft.NET\Framework\v4.0.30319' }
if (-not $csc) { $csc = Join-Path $fw 'csc.exe' }
if (-not (Test-Path $csc)) { throw "No C# compiler found (looked for Visual Studio's and $fw\csc.exe)." }

$refs = @('System.dll', 'System.Core.dll', 'System.Xml.dll', 'System.Xaml.dll', 'System.Web.Extensions.dll', 'System.Windows.Forms.dll', 'System.IO.Compression.dll', 'System.IO.Compression.FileSystem.dll',
          'WPF\PresentationFramework.dll', 'WPF\PresentationCore.dll', 'WPF\WindowsBase.dll') |
    ForEach-Object { '/reference:' + (Join-Path $fw $_) }

$obj = Join-Path $here 'obj'
New-Item -ItemType Directory -Force $obj | Out-Null
$title = if ($Payload) { 'VIctyx Setup' } else { 'VIctyx' }
$about = Join-Path $obj 'About.cs'
@"
using System.Reflection;
[assembly: AssemblyTitle("$title")]
[assembly: AssemblyProduct("VIctyx")]
[assembly: AssemblyCompany("VIctyx")]
[assembly: AssemblyCopyright("GPL-3.0-or-later")]
[assembly: AssemblyVersion("$Version.0")]
[assembly: AssemblyFileVersion("$Version.0")]
[assembly: AssemblyInformationalVersion("$Name")]
"@ | Set-Content -LiteralPath $about -Encoding utf8
$cs = @(@('VIctyx.cs', 'AddOns.cs', 'Updates.cs', 'Setup.cs', 'Mods.cs', 'Checks.cs', 'Sessions.cs', 'Storage.cs', 'UserPresets.cs', 'WindowSize.cs', 'ModBrowser.cs') | ForEach-Object { Join-Path $here $_ }) + $about
$xaml = Join-Path $here 'Window.xaml'
$common = @('/nologo', '/noconfig', '/nostdlib-', '/optimize+', '/platform:anycpu', '/target:winexe', "/resource:$xaml,Window.xaml", "/resource:$(Join-Path $here 'Setup.xaml'),Setup.xaml") + $refs

# First without an icon, to draw the icon with the launcher's own drawing; then the real build with it.
$plain = Join-Path $obj 'VIctyx-plain.exe'
& $csc @common "/out:$plain" @cs
if ($LASTEXITCODE -ne 0) { throw "The compiler stopped (exit $LASTEXITCODE)." }
$ico = Join-Path $obj 'victyx.ico'
$p = Start-Process -FilePath $plain -ArgumentList @('--icon', "`"$ico`"") -Wait -PassThru
if ($p.ExitCode -ne 0 -or -not (Test-Path $ico)) { throw 'Drawing the icon failed.' }
$packed = @(if ($Payload) { "/resource:$Payload,release.zip" })
& $csc @common @packed "/win32icon:$ico" "/out:$Out" @cs
if ($LASTEXITCODE -ne 0) { throw "The compiler stopped (exit $LASTEXITCODE)." }
Write-Host "Built $Out"
