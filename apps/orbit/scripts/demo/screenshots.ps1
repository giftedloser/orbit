# Takes screenshots of the real app on Windows, in a tidy demo home:
#   scripts\demo\screenshots.ps1 <work-dir> [-Exe <path>] [-Library]
# Writes apps\orbit\assets\screenshot-windows.png; with -Library, the docked
# library in apps\orbit\assets\library-windows.png.
# Needs a release build (cargo build --release -p orbit -p orbit-cli).
#
# The window itself is captured, not the screen, so nothing else on the desktop
# can end up in the picture. The demo project and its scripts are made up; the
# app, the shell and everything drawn are real.
param(
    [Parameter(Mandatory = $true)][string]$WorkDir,
    [string]$Theme = "Orbit",
    [string]$Out = "",
    [string]$Exe = "",
    [switch]$Library
)
$ErrorActionPreference = "Stop"
. "$PSScriptRoot\..\..\..\..\scripts\capture.ps1"
$repo = (Resolve-Path "$PSScriptRoot\..\..\..\..").Path
$app = if ($Exe) { $Exe } else { Join-Path $repo "target\release\orbit-app.exe" }
if (-not (Test-Path $app)) { throw "no release build at $app" }
$name = if ($Library) { "library-windows.png" } else { "screenshot-windows.png" }
if (-not $Out) { $Out = Join-Path $repo "apps\orbit\assets\$name" }

New-Item -ItemType Directory -Force $WorkDir | Out-Null
$work = (Resolve-Path $WorkDir).Path
$config = Join-Path $work "config"
$project = Join-Path $work "orbit"
foreach ($dir in @($config, $project)) {
    if (Test-Path $dir) { Remove-Item -Recurse -Force -Confirm:$false $dir }
}
New-Item -ItemType Directory -Force $config, "$project\scripts", "$project\src" | Out-Null

# A small git project to type in.
Set-Content "$project\Cargo.toml" "[package]`nname = `"orbit`"`nversion = `"2.4.1`"`n"
Set-Content "$project\README.md" "# orbit`n`nRealtime event fan-out.`n"
Set-Content "$project\src\main.rs" "fn main() {`n    orbit::serve();`n}`n"
Set-Content "$project\scripts\check.ps1" @'
"checking 3 services"; Start-Sleep -Milliseconds 300
"  api      running   uptime 14 days"; Start-Sleep -Milliseconds 150
"  worker   running   uptime 14 days"; Start-Sleep -Milliseconds 150
"  billing  failed    connection refused (198.51.100.7:5432)"; Start-Sleep -Milliseconds 200
"error: 1 of 3 services is down"
exit 1
'@
Set-Content "$project\scripts\deploy.ps1" @'
param([string]$Target = "staging")
function s($ms) { Start-Sleep -Milliseconds $ms }
"-> building orbit v2.4.1"; s 350
"  compiled 148 crates in 12.4s"; s 250
"-> running tests"; s 300
foreach ($t in "api::auth", "api::rate_limit", "db::migrations", "queue::retry", "ws::fanout") {
    "  test $t ... ok"; s 90
}
"  warning: unused variable retries in src/queue.rs:88"; s 300
"-> deploying to $Target"; s 400
"  192.0.2.21   edge-1   healthy   38ms"; s 200
"  192.0.2.22   edge-2   healthy   41ms"; s 200
"  192.0.2.23   edge-3   timeout after 3000ms"; s 500
"  retrying edge-3 ... ok"; s 300
"$([char]0x2713) deployed 3/3 nodes in 41.2s $([char]0xB7) p95 latency 44ms $([char]0xB7) 99.98% success"
'@
Push-Location $project
try {
    $env:GIT_AUTHOR_NAME = "demo"; $env:GIT_AUTHOR_EMAIL = "demo@example.com"
    $env:GIT_COMMITTER_NAME = "demo"; $env:GIT_COMMITTER_EMAIL = "demo@example.com"
    git init -q -b main; git add -A; git commit -qm "Initial fan-out server"
    foreach ($m in "Add rate limiting to the API", "Retry failed queue jobs with backoff",
        "Websocket fan-out for live dashboards", "Deploy script with health checks") {
        Add-Content CHANGES $m; git add -A; git commit -qm $m
    }
} finally {
    Pop-Location
    Remove-Item Env:GIT_AUTHOR_NAME, Env:GIT_AUTHOR_EMAIL, Env:GIT_COMMITTER_NAME, Env:GIT_COMMITTER_EMAIL
}

# TOML wants forward slashes or doubled backslashes in a path.
$cwd = $project -replace '\\', '/'
Set-Content "$config\settings.toml" @"
[appearance]
theme = "$Theme"
terminal_font_size = 14.0
ui_font_size = 12.5
show_herdr = false
library_docked = $(if ($Library) { 'true' } else { 'false' })
library_open = "$(if ($Library) { 'scripts' } else { '' })"

[terminal]
restore_session = false
github_status = false
notify_finished = false

[shell]
program = "pwsh.exe"
args = ["-NoLogo", "-NoProfile", "-ExecutionPolicy", "Bypass"]
working_directory = "$cwd"
"@

$scripts = @(
    @("Restart API", "Daily", "systemctl restart api"),
    @("Tail logs", "Daily", "tail -f /var/log/{{service:api}}.log"),
    @("Deploy", "Release", "./scripts/deploy.ps1 {{target:staging}}"),
    @("Tag a release", "Release", "git tag {{version}}"),
    @("Disk space", "Servers", "df -h"),
    @("Top processes", "Servers", "ps aux --sort=-%cpu")
)
$toml = for ($i = 0; $i -lt $scripts.Count; $i++) {
    $s = $scripts[$i]
    "[[script]]`nid = `"demo$i`"`nname = `"$($s[0])`"`nfolder = `"$($s[1])`"`nbody = `"$($s[2])`"`n"
}
Set-Content "$config\scripts.toml" ($toml -join "`n")

# A quiet prompt (the folder and a chevron), kept inside Orbit's own prompt
# hook so command blocks still work; then a clean screen. PSReadLine types its
# arguments in white, which a light theme can't show: the theme's own text instead.
$prompt = '$global:__OrbitPrompt = { "$([char]27)[38;5;243morbit$([char]27)[0m $([char]27)[38;5;173m$([char]0x276f)$([char]27)[0m " }; Set-PSReadLineOption -Colors @{ Default = "$([char]27)[39m"; Number = "$([char]27)[39m" }; Clear-Host\n'
$steps = @(
    "wait:4500", "type:$prompt", "wait:2500",
    "type:git log --oneline -4\n", "wait:2500",
    "type:./scripts/check.ps1\n", "wait:4000",
    $(if (-not $Library) { "split!", "wait:4500", "type:$prompt", "wait:2500" }),
    "type:./scripts/deploy.ps1 production\n", "wait:9000",
    "wait:60000"
) | ForEach-Object { $_ } | Where-Object { $_ }
$steps = $steps -join "@@"

$env:ORBIT_CONFIG_DIR = $config
$env:ORBIT_WINDOW_SIZE = "1440x810"
$env:ORBIT_DEMO = $steps
$env:ORBIT_RECORD = "unused"   # runs the demo steps; recording itself is macOS-only
# The demo folder is home, so the pane header reads ~/orbit.
$homeWas = $env:USERPROFILE
$env:USERPROFILE = $work
$proc = Start-Process -FilePath $app -PassThru
try {
    # The steps above take about 34 seconds; then the window is as it should be.
    Start-Sleep -Seconds 38

    Save-AppWindow $proc $Out
} finally {
    $env:USERPROFILE = $homeWas
    Stop-Process -Id $proc.Id -Force -Confirm:$false -ErrorAction SilentlyContinue
    Remove-Item Env:ORBIT_CONFIG_DIR, Env:ORBIT_WINDOW_SIZE, Env:ORBIT_DEMO, Env:ORBIT_RECORD
}
