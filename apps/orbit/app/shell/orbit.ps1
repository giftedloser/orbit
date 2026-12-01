# Orbit command blocks for PowerShell (OSC 133 marks).
if ($global:__OrbitHooked) { return }
$global:__OrbitHooked = $true
# This session's secret: Orbit ignores marks that don't carry it, so output
# can't fake a command block. Kept out of the environment of what you run.
$global:__OrbitK = if ($env:ORBIT_NONCE) { ";nonce=$env:ORBIT_NONCE" } else { '' }
Remove-Item Env:ORBIT_NONCE -ErrorAction SilentlyContinue
if ($env:ORBIT_BIN_DIR) { $env:PATH += ";$env:ORBIT_BIN_DIR" }
# `duit` was this command's name before the rename.
if (-not (Get-Command duit -ErrorAction SilentlyContinue)) { Set-Alias -Name duit -Value orbit -Scope Global }
# Shell Studio tools first, so the prompt we wrap is theirs.
$__studio = Join-Path $PSScriptRoot 'studio.ps1'
if (Test-Path $__studio) { . $__studio }
$global:__OrbitPrompt = $function:prompt

function global:prompt {
    $ok = $?
    $code = $global:LASTEXITCODE
    # PSReadLine's ListView predictions need 50 columns and warn at every
    # prompt in a narrower pane: use the inline view there, ListView again
    # once the pane is wide enough.
    try {
        $w = $Host.UI.RawUI.WindowSize.Width
        $view = (Get-PSReadLineOption).PredictionViewStyle
        if ($w -lt 50 -and "$view" -eq 'ListView') {
            Set-PSReadLineOption -PredictionViewStyle InlineView
            $global:__OrbitListView = $true
        } elseif ($w -ge 50 -and $global:__OrbitListView) {
            Set-PSReadLineOption -PredictionViewStyle ListView
            $global:__OrbitListView = $false
        }
    } catch {}
    $e = [char]27; $bel = [char]7; $k = $global:__OrbitK
    $status = if ($ok) { 0 } elseif ($code) { $code } else { 1 }
    $out = "$e]133;D$k;$status$bel"
    # Orbit can't see a Windows shell's folder; the prompt says where it is.
    if ($PWD.Provider.Name -eq 'FileSystem') { $out += "$e]133;P$k;cwd=$($PWD.ProviderPath)$bel" }
    $out += "$e]133;A$k$bel"
    $out += & $global:__OrbitPrompt
    $out += "$e]133;B$k$bel"
    $global:LASTEXITCODE = $code
    return $out
}

if (Get-Module PSReadLine) {
    Set-PSReadLineKeyHandler -Chord Enter -ScriptBlock {
        [Console]::Write("$([char]27)]133;C$($global:__OrbitK)$([char]7)")
        [Microsoft.PowerShell.PSConsoleReadLine]::AcceptLine()
    }
}
