# Builds the Windows installers with Inno Setup 6:
#   scripts\package.ps1 [-Apps <app>,<app>] [-OutDir <dir>]
# With no names, every app here: each has a packaging\package.psd1 that says
# what to build. The version comes from the Cargo.toml it names.
param(
    [string[]]$Apps = @(),
    [string]$OutDir = ""
)
$ErrorActionPreference = "Stop"
$repo = (Resolve-Path "$PSScriptRoot\..").Path
if (-not $OutDir) { $OutDir = Join-Path $repo "dist" }
New-Item -ItemType Directory -Force $OutDir | Out-Null
$out = (Resolve-Path $OutDir).Path
$iscc = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
if (-not (Test-Path $iscc)) { throw "Inno Setup 6 not found at $iscc" }
if (-not (Get-Command cargo-about -ErrorAction SilentlyContinue)) {
    throw "cargo-about not found; install it with: cargo install --locked --features cli cargo-about@0.9.3"
}

$build = @{}
foreach ($f in Get-ChildItem "$repo\apps\*\packaging\package.psd1") {
    $build[$f.Directory.Parent.Name] = Import-PowerShellDataFile $f.FullName
}
if (-not $Apps) { $Apps = @($build.Keys | Sort-Object) }
foreach ($app in $Apps) {
    if (-not $build.ContainsKey($app)) { throw "No app called '$app' here. There is: $(($build.Keys | Sort-Object) -join ', ')" }
}

# Panic messages carry source paths; write the user folder as ~. A target of
# its own, so everyday builds keep their cache.
$target = Join-Path $repo "target\package"

# THIRD-PARTY-NOTICES.txt for one app: its shipped Rust dependencies (cargo-about,
# from about.toml and about.hbs), then the font and icon licenses from the kit.
function New-Notices([string]$App) {
    $dir = Join-Path $target "notices\$App"
    New-Item -ItemType Directory -Force $dir | Out-Null
    $file = Join-Path $dir "THIRD-PARTY-NOTICES.txt"
    cargo about generate --locked --fail -m "apps\$App\app\Cargo.toml" --target x86_64-pc-windows-msvc -o $file about.hbs
    if ($LASTEXITCODE) { throw "$App third-party notices were not generated" }
    $rule = "=" * 80
    $attribution = Join-Path $repo "apps/$App/packaging/attribution.txt"
    if (Test-Path -LiteralPath $attribution) { Add-Content -LiteralPath $file -Value ("", $rule, (Get-Content -Raw $attribution)) }
    foreach ($extra in @(
            @("Geist, Geist Mono and Geist Serif fonts (SIL Open Font License 1.1)", "kit\assets\fonts\OFL.txt"),
            @("Phosphor Icons (MIT)", "kit\assets\icons\LICENSE-phosphor"))) {
        Add-Content -LiteralPath $file -Value ("", $rule, $extra[0], "", (Get-Content -Raw $extra[1]))
    }
    $file
}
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
        $notices = New-Notices $app
        & $iscc /Qp "/O$out" "/DAppVersion=$version" "/DSourceExe=$target\dist\$($b.exe)" "/DNotices=$notices" "apps\$app\packaging\$app.iss"
        if ($LASTEXITCODE) { throw "$app was not packaged" }
        "wrote $out\$($b.name)-$version-windows-x64-setup.exe"
    }
} finally {
    Pop-Location
    $env:CARGO_ENCODED_RUSTFLAGS = $saved
}
