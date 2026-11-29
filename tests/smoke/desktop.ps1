param(
    [string]$Binary = 'target/release/CrabMon.exe'
)

$ErrorActionPreference = 'Stop'
$workspace = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$source = (Resolve-Path -LiteralPath $Binary).Path
$scratch = Join-Path $workspace "target/ui-smoke-$([Guid]::NewGuid().ToString('N'))"
$profile = Join-Path $scratch 'CrabMonData/config'
New-Item -ItemType Directory -Path $profile -Force | Out-Null
$exe = Join-Path $scratch 'CrabMon.exe'
Copy-Item -LiteralPath $source -Destination $exe
@'
theme = "Dark"
pause_unfocused = false
'@ | Set-Content -LiteralPath (Join-Path $profile 'settings.toml') -Encoding utf8
$fixtures = Join-Path $scratch 'fixtures'
cargo run --manifest-path (Join-Path $workspace 'Cargo.toml') --locked -p crabmon-emulation --example smoke_roms -- $fixtures
if ($LASTEXITCODE -ne 0) { throw 'Could not generate the original fixtures.' }

function Invoke-CrabMonCapture([string]$name, [string[]]$arguments) {
    $png = Join-Path $scratch "$name.png"
    $launch = [Diagnostics.ProcessStartInfo]::new($exe)
    $launch.WindowStyle = [Diagnostics.ProcessWindowStyle]::Hidden
    $launch.WorkingDirectory = $scratch
    foreach ($arg in @('--portable','--qa-capture',$png) + $arguments) {
        $launch.ArgumentList.Add($arg)
    }
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $process = [Diagnostics.Process]::Start($launch)
    $peakWorkingSet = 0L
    $windowMs = $null
    $captureMs = $null
    try {
        while (!$process.WaitForExit(25) -and $timer.ElapsedMilliseconds -lt 40000) {
            if ($null -eq $captureMs -and (Test-Path -LiteralPath $png -PathType Leaf)) {
                $captureMs = $timer.ElapsedMilliseconds
            }
            try {
                $process.Refresh()
                $peakWorkingSet = [Math]::Max($peakWorkingSet, $process.PeakWorkingSet64)
                if ($null -eq $windowMs -and $process.MainWindowHandle -ne [IntPtr]::Zero) {
                    $windowMs = $timer.ElapsedMilliseconds
                }
            } catch [InvalidOperationException] {}
        }
        if (!$process.HasExited) {
            $process.Kill()
            $process.WaitForExit()
            throw "CrabMon '$name' timed out."
        }
        if ($process.ExitCode -ne 0 -or !(Test-Path -LiteralPath $png -PathType Leaf)) {
            throw "CrabMon '$name' did not capture a frame."
        }
    } finally {
        $process.Dispose()
    }
    $image = [Drawing.Bitmap]::new($png)
    try {
        if ($image.Width -lt 400 -or $image.Height -lt 300) { throw "Capture '$name' was too small." }
        [pscustomobject]@{
            Scenario = $name
            FirstWindowMs = $windowMs
            CaptureObservedMs = $captureMs
            PeakWorkingSetMiB = [Math]::Round($peakWorkingSet / 1MB, 2)
            Capture = $png
        }
    } finally {
        $image.Dispose()
    }
}

Add-Type -AssemblyName System.Drawing
Invoke-CrabMonCapture 'safe' @('--safe-mode')
foreach ($file in Get-ChildItem -LiteralPath $fixtures -File) {
    Invoke-CrabMonCapture $file.Extension.TrimStart('.') @('--open',$file.FullName,'--qa-capture-frame')
}
Invoke-CrabMonCapture 'library' @()
Invoke-CrabMonCapture 'zen' @('--resume','--zen','--qa-capture-frame')
$saves = @(Get-ChildItem -LiteralPath (Join-Path $scratch 'CrabMonData/saves') -Filter '*.sav' -File)
$states = @(Get-ChildItem -LiteralPath (Join-Path $scratch 'CrabMonData/states') -Filter '*.recovery.crabstate' -File)
if ($saves.Count -ne 3 -or $states.Count -ne 3) { throw 'Expected independent battery and recovery files for all three consoles.' }
foreach ($save in $saves) {
    $battery = [IO.File]::OpenRead($save.FullName)
    try {
        if ($battery.ReadByte() -ne 0x42) { throw "The expected test marker is missing in '$($save.Name)'." }
    } finally {
        $battery.Dispose()
    }
}
$preferences = Get-Content -LiteralPath (Join-Path $profile 'settings.toml') -Raw
if ($preferences -notmatch '(?m)^theme = "Dark"$') { throw 'Theme preference was lost on exit.' }
