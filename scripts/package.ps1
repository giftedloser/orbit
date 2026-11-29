# Builds the Windows installers with Inno Setup 6:
#   scripts\package.ps1 [-Apps orbit,moon,reach] [-OutDir <dir>]
# With no names, all three. Each app's version comes from its Cargo.toml.
param(
    [ValidateSet("orbit", "moon", "reach")][string[]]$Apps = @("orbit"),
    [string]$OutDir = ""
)
$ErrorActionPreference = "Stop"
$repo = (Resolve-Path "$PSScriptRoot\..").Path
if (-not $OutDir) { $OutDir = Join-Path $repo "dist" }
New-Item -ItemType Directory -Force $OutDir | Out-Null
$out = (Resolve-Path $OutDir).Path
$iscc = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
if (-not (Test-Path $iscc)) { throw "Inno Setup 6 not found at $iscc" }

$build = @{
    orbit = @{ name = "Orbit"; manifest = "Cargo.toml"; crates = @("-p", "orbit", "-p", "orbit-cli"); exe = "orbit-app.exe" }
    moon  = @{ name = "Moon"; manifest = "apps\moon\app\Cargo.toml"; crates = @("-p", "moon"); exe = "moon-app.exe" }
    reach = @{ name = "Reach"; manifest = "apps\reach\app\Cargo.toml"; crates = @("-p", "reach"); exe = "reach.exe" }
}

# Panic messages carry source paths; write the user folder as ~. A target of
# its own, so everyday builds keep their cache.
$target = Join-Path $repo "target\package"
$saved = $env:CARGO_ENCODED_RUSTFLAGS
$env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=~"
Push-Location $repo
try {
    foreach ($app in $Apps) {
        $b = $build[$app]
        $crates = $b.crates
        $version = (Select-String -Path $b.manifest -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
        cargo build --locked --profile dist --target-dir $target @crates
        if ($LASTEXITCODE) { throw "$app did not build" }
        & $iscc /Qp "/O$out" "/DAppVersion=$version" "/DSourceExe=$target\dist\$($b.exe)" "apps\$app\packaging\$app.iss"
        if ($LASTEXITCODE) { throw "$app was not packaged" }
        "wrote $out\$($b.name)-$version-windows-x64-setup.exe"
    }
} finally {
    Pop-Location
    $env:CARGO_ENCODED_RUSTFLAGS = $saved
}
