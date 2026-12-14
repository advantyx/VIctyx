# Builds a Windows release: VIctyx-<Tag>.zip and VIctyx-Setup-<Tag>.exe, with SHA256SUMS.txt, into -Out.
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools\release\package.ps1 -Agility <folder> -Out <folder>
#
# -Agility  the unpacked NuGet package Microsoft.Direct3D.D3D12 1.620.2
# -Version  <beta>.<count>: 0.2.0 is Beta 0.2, and 0.2.1 the first experimental build made after it
# -Channel  stable, or experimental (the launcher's Updates tab tells them apart)
# -Target   Cargo's target folder for the release engine (default target\release-build)
# -NoBuild  takes the engine already built there
#
# The engine is built in a folder of its own with this PC's folders taken out of it (--remap-path-prefix), and the
# whole package is searched for them before it is packed.
param(
    [Parameter(Mandatory)][string]$Agility,
    [Parameter(Mandatory)][string]$Out,
    [string]$Version = '0.1.0',
    [ValidateSet('stable', 'experimental')][string]$Channel = 'stable',
    [string]$Target,
    [int]$Jobs = 0,
    [switch]$NoBuild
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
if ($Version -notmatch '^(\d+\.\d+)\.(\d+)$') { throw "-Version is three numbers, such as 0.2.1." }
$beta = $Matches[1]
if (($Channel -eq 'stable') -ne ($Matches[2] -eq '0')) { throw "A stable release is $beta.0; an experimental build counts up from $beta.1." }
$Name = if ($Channel -eq 'stable') { "Beta $beta" } else { "Experimental $Version" }
$Tag = $Name.ToLowerInvariant().Replace(' ', '-')
if (-not $Target) { $Target = Join-Path $root 'target\release-build' }
$triple = 'x86_64-pc-windows-msvc'
# (Named whole: a PC whose rustup defaults to the GNU host would build with that.)
$toolchain = '+' + [regex]::Match([IO.File]::ReadAllText((Join-Path $root 'rust-toolchain.toml')), 'channel\s*=\s*"([^"]+)"').Groups[1].Value + "-$triple"
$utf8 = New-Object Text.UTF8Encoding $false
if (@(& git -C $root status --porcelain).Count) { throw 'There are uncommitted changes: a release is built from a commit.' }

# --- The engine ---------------------------------------------------------------------------------------------------
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
if (-not $NoBuild) {
    $kept = @{}
    $sep = [string][char]0x1f
    $set = @{
        CARGO_TARGET_DIR = $Target
        VICTYX_BUILD = $Tag
        CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$cargoHome=cargo$sep--remap-path-prefix=$root=victyx"
        # (The C++ sources of crates: __FILE__ in their asserts.)
        CXXFLAGS = "/d1trimfile:$cargoHome\ /d1trimfile:$root\"
        CFLAGS = "/d1trimfile:$cargoHome\ /d1trimfile:$root\"
    }
    foreach ($k in $set.Keys) { $kept[$k] = [Environment]::GetEnvironmentVariable($k); [Environment]::SetEnvironmentVariable($k, $set[$k]) }
    Push-Location $root
    try {
        $what = @('build', '--release', '--locked', '-p', 'victyx-engine')
        if ($Jobs) { $what += @('-j', "$Jobs") }
        & cargo $toolchain @what
        if ($LASTEXITCODE) { throw "cargo stopped (exit $LASTEXITCODE)." }
    } finally {
        Pop-Location
        foreach ($k in $kept.Keys) { [Environment]::SetEnvironmentVariable($k, $kept[$k]) }
    }
}
$engine = Join-Path $Target 'release\victyx-engine.exe'

# --- The files ----------------------------------------------------------------------------------------------------
New-Item -ItemType Directory -Force $Out | Out-Null
$stage = Join-Path $Out 'VIctyx'
if (Test-Path $stage) {
    if (-not (Test-Path (Join-Path $stage 'bin\files.txt')) -and @(Get-ChildItem $stage).Count) { throw "$stage holds something else than an earlier package." }
    Remove-Item -LiteralPath $stage -Recurse -Force
}
$bin = Join-Path $stage 'bin'
$licenses = Join-Path $stage 'licenses'
foreach ($d in 'D3D12', 'shader-replace') { New-Item -ItemType Directory -Force (Join-Path $bin $d) | Out-Null }
New-Item -ItemType Directory -Force $licenses | Out-Null

Copy-Item -LiteralPath $engine -Destination $bin
& powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $root 'launcher\build.ps1') -Out (Join-Path $stage 'VIctyx.exe') -Version $Version -Name $Name
if ($LASTEXITCODE) { throw 'The launcher was not built.' }

$core = Join-Path $Agility 'build\native\bin\x64\D3D12Core.dll'
if (-not (Get-Item -LiteralPath $core).VersionInfo.FileVersion.StartsWith('1.620.')) { throw "$core is not version 1.620." }
Copy-Item -LiteralPath $core -Destination (Join-Path $bin 'D3D12')
# Microsoft's C++ runtime beside the engine: not every Windows has it.
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
$vs = & $vswhere -latest -products * -property installationPath | Select-Object -First 1
$crt = Get-ChildItem (Join-Path $vs 'VC\Redist\MSVC\*\x64\*.CRT\vcruntime140.dll') | Sort-Object { [version]$_.VersionInfo.FileVersion } | Select-Object -Last 1
foreach ($f in 'msvcp140.dll', 'vcruntime140.dll', 'vcruntime140_1.dll') { Copy-Item -LiteralPath (Join-Path $crt.DirectoryName $f) -Destination $bin }

# The compiled replacement shaders that have a source now (an older build's stay in the folder), without the
# counters only a diagnostics build loads.
$built = Join-Path $root 'target\shader-replace'
$sources = Join-Path $root 'shaders\replace'
foreach ($f in Get-ChildItem -LiteralPath $built -Recurse -File) {
    $rel = $f.FullName.Substring($built.Length + 1)
    if ($rel -like 'rt-counts\*') { continue }
    $from = if ($f.Extension -eq '.dxil') { $f.BaseName + '.hlsl' } elseif ($f.Extension -in '.views', '.interface') { $f.Name } else { continue }
    if (-not (Test-Path -LiteralPath (Join-Path $sources $from))) { continue }
    $to = Join-Path $bin "shader-replace\$rel"
    New-Item -ItemType Directory -Force (Split-Path -Parent $to) | Out-Null
    Copy-Item -LiteralPath $f.FullName -Destination $to
}
foreach ($f in Get-ChildItem -LiteralPath $sources -Filter *.hlsl) {
    if (-not (Test-Path -LiteralPath (Join-Path $bin "shader-replace\$($f.BaseName).dxil"))) { throw "No compiled shader for $($f.Name)." }
}

# --- Licenses -----------------------------------------------------------------------------------------------------
Copy-Item -LiteralPath (Join-Path $root 'LICENSE') -Destination (Join-Path $licenses 'VIctyx.txt')
Copy-Item -LiteralPath (Join-Path $Agility 'LICENSE.txt') -Destination (Join-Path $licenses 'Microsoft-DirectX-12-runtime.txt')
Push-Location $root
try {
    $used = @(& cargo $toolchain tree -p victyx-engine -e normal --target $triple --prefix none -f '{p}') | ForEach-Object { ($_ -split ' ')[0, 1] -join ' ' } | Sort-Object -Unique
    $packages = (& cargo $toolchain metadata --format-version 1 --locked --filter-platform $triple | Out-String | ConvertFrom-Json).packages
} finally { Pop-Location }
$text = New-Object Text.StringBuilder
[void]$text.AppendLine("Libraries built into victyx-engine.exe, with their licenses.`r`n")
foreach ($p in $packages | Where-Object { $_.source -and $used -contains "$($_.name) v$($_.version)" } | Sort-Object name, version) {
    [void]$text.AppendLine(('=' * 100) + "`r`n$($p.name) $($p.version)   $($p.license)   $($p.repository)`r`n")
    $dir = Split-Path -Parent $p.manifest_path
    $files = @(Get-ChildItem -LiteralPath $dir -Recurse -File | Where-Object { $_.Name -match '^(LICEN[SC]E|COPYING|NOTICE|UNLICENSE)' -and $_.Length -lt 100KB })
    foreach ($f in $files) { [void]$text.AppendLine([IO.File]::ReadAllText($f.FullName).Trim() + "`r`n") }
    if (-not $files.Count) { [void]$text.AppendLine("By $(($p.authors | ForEach-Object { $_ -replace '\s*<[^>]*>', '' }) -join ', ')`r`n") }
}
[IO.File]::WriteAllText((Join-Path $licenses 'Libraries.txt'), $text.ToString(), $utf8)

[IO.File]::WriteAllText((Join-Path $stage 'README.txt'), @"
VIctyx $Name

1. Put this folder anywhere outside the game's folder, not in Program Files.
2. Start VIctyx.exe, choose your game folder (your own copy, build 1.0.2.1) and press Launch.
3. The first start prepares every shader at the title screen. It can take well over 15 minutes.

No game files are included. Saves, settings and prepared shaders go in VIctyx-data, beside this folder.
F9 shows the performance panel in the game, F10 the settings.

The launcher offers to download AMD FSR or NVIDIA DLSS, which make the game much faster.

To update, use the launcher's Updates tab, or replace VIctyx.exe and the bin folder.

Windows needed: 10 or 11, with a DirectX 12 card and a current graphics driver.
Source code and help: https://github.com/advantyx/VIctyx
VIctyx is free software under the GNU General Public License 3.0 or later: see the licenses folder.
"@.Replace("`r`n", "`n").Replace("`n", "`r`n"), $utf8)

# What the launcher's Updates tab reads of the copy it is in.
$commit = (& git -C $root rev-parse HEAD).Trim()
[IO.File]::WriteAllText((Join-Path $bin 'release.txt'), "tag=$Tag`nname=$Name`nchannel=$Channel`ncommit=$commit`n", $utf8)

# --- Checks -------------------------------------------------------------------------------------------------------
$all = @(Get-ChildItem -LiteralPath $stage -Recurse -File)
$latin = [Text.Encoding]::GetEncoding(28591)
$private = @($env:USERNAME, $env:COMPUTERNAME, $cargoHome, $root) | Where-Object { $_ } | Sort-Object -Unique
foreach ($f in $all) {
    # (Files of others, as they came.)
    if ($f.FullName -like "$bin\D3D12\*" -or $f.Name -match '^(msvcp|vcruntime)140') { continue }
    $bytes = [IO.File]::ReadAllBytes($f.FullName)
    foreach ($seen in $latin.GetString($bytes), [Text.Encoding]::Unicode.GetString($bytes)) {
        foreach ($w in $private) {
            foreach ($v in $w, $w.Replace('\', '/')) {
                if ($seen -cmatch ('(?<![A-Za-z])' + [regex]::Escape($v) + '(?![A-Za-z])')) { throw "$($f.Name) holds this PC's `"$v`"." }
            }
        }
    }
}
$list = foreach ($f in $all | Sort-Object FullName) { (Get-FileHash -LiteralPath $f.FullName).Hash.ToLowerInvariant() + '  ' + $f.FullName.Substring($stage.Length + 1) }
[IO.File]::WriteAllText((Join-Path $bin 'files.txt'), ($list -join "`n") + "`n", $utf8)

# --- The two downloads --------------------------------------------------------------------------------------------
Add-Type -AssemblyName System.IO.Compression
$when = [DateTimeOffset]::Parse((& git -C $root show -s --format=%cI HEAD))
$zip = Join-Path $Out "VIctyx-$Tag.zip"
$setup = Join-Path $Out "VIctyx-Setup-$Tag.exe"
foreach ($f in $zip, $setup) { if (Test-Path -LiteralPath $f) { Remove-Item -LiteralPath $f } }
$file = [IO.File]::Create($zip)
$archive = New-Object IO.Compression.ZipArchive $file, ([IO.Compression.ZipArchiveMode]::Create)
try {
    foreach ($f in Get-ChildItem -LiteralPath $stage -Recurse -File | Sort-Object FullName) {
        $e = $archive.CreateEntry('VIctyx/' + $f.FullName.Substring($stage.Length + 1).Replace('\', '/'), [IO.Compression.CompressionLevel]::Optimal)
        $e.LastWriteTime = $when
        $to = $e.Open(); $from = [IO.File]::OpenRead($f.FullName)
        try { $from.CopyTo($to) } finally { $from.Dispose(); $to.Dispose() }
    }
} finally { $archive.Dispose(); $file.Dispose() }
& powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $root 'launcher\build.ps1') -Out $setup -Payload $zip -Version $Version -Name $Name
if ($LASTEXITCODE) { throw 'The setup was not built.' }
$sums = foreach ($f in $setup, $zip) { (Get-FileHash -LiteralPath $f).Hash.ToLowerInvariant() + '  ' + (Split-Path -Leaf $f) }
[IO.File]::WriteAllText((Join-Path $Out 'SHA256SUMS.txt'), ($sums -join "`n") + "`n", $utf8)
$sums
Get-Item -LiteralPath $setup, $zip | ForEach-Object { '{0}  {1:n1} MB' -f $_.Name, ($_.Length / 1MB) }
