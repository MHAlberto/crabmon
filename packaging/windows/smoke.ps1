param(
    [Parameter(Mandatory)][string]$Executable,
    [string]$Installer,
    [string]$Portable,
    [switch]$ExpectUpdater,
    [Parameter(Mandatory)][string]$Version,
    [Parameter(Mandatory)][string]$Scratch
)

$ErrorActionPreference = 'Stop'
$scratchRoot = [IO.Path]::GetFullPath($Scratch)
New-Item -ItemType Directory -Path $scratchRoot | Out-Null

function Invoke-CheckedProcess([string]$File, [string[]]$Arguments) {
    $process = Start-Process -FilePath $File -ArgumentList $Arguments -WindowStyle Hidden -Wait -PassThru
    if ($process.ExitCode -ne 0) {
        throw "$(Split-Path $File -Leaf) exited with $($process.ExitCode)."
    }
}

function Test-CrabMonExecutable([string]$File) {
    $File = (Resolve-Path -LiteralPath $File).Path
    $resource = (Get-Item -LiteralPath $File).VersionInfo
    if ($resource.ProductName -ne 'CrabMon' -or $resource.ProductVersion -ne $Version -or $resource.CompanyName -ne 'CrabMon project') {
        throw 'CrabMon PE product name, company or version does not match.'
    }
    $output = Join-Path $scratchRoot 'command-output.txt'
    $process = Start-Process -FilePath $File -ArgumentList '--version' -RedirectStandardOutput $output -WindowStyle Hidden -Wait -PassThru
    if ($process.ExitCode -ne 0 -or (Get-Content -LiteralPath $output -Raw) -notmatch [regex]::Escape($Version)) {
        throw 'CrabMon --version failed.'
    }
    $process = Start-Process -FilePath $File -ArgumentList '--help' -RedirectStandardOutput $output -WindowStyle Hidden -Wait -PassThru
    if ($process.ExitCode -ne 0 -or (Get-Content -LiteralPath $output -Raw) -notmatch '--portable') {
        throw 'CrabMon --help failed.'
    }
}

Test-CrabMonExecutable $Executable

if ($Portable) {
    $path = Join-Path $scratchRoot 'Portable CrábMon'
    Expand-Archive -LiteralPath $Portable -DestinationPath $path
    if (-not (Test-Path -LiteralPath (Join-Path $path 'CrabMon.portable') -PathType Leaf)) {
        throw 'Portable marker is missing.'
    }
    if (Test-Path -LiteralPath (Join-Path $path 'CrabMonUpdater.exe')) {
        throw 'The Windows installer updater must be absent from the portable package.'
    }
    Test-CrabMonExecutable (Join-Path $path 'CrabMon.exe')
}

if ($Installer) {
    $path = Join-Path $scratchRoot 'Instalación CrábMon'
    $progId = 'HKCU:\Software\Classes\CrabMon.ROM'
    $uninstall = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{5F8C3BCD-9D6B-49BA-90D8-374BFA430DB2}_is1'
    $shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'CrabMon.lnk'
    if ((Test-Path -LiteralPath $progId) -or (Test-Path -LiteralPath $uninstall) -or (Test-Path -LiteralPath $shortcut)) {
        throw 'The packaging smoke test requires a profile without an existing CrabMon installation.'
    }
    $defaultKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.gb\UserChoice'
    $defaultBefore = (Get-ItemProperty -LiteralPath $defaultKey -ErrorAction SilentlyContinue).ProgId
    $setupArgs = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/TASKS=fileassoc', ('/DIR="' + $path + '"'), ('/LOG="' + (Join-Path $scratchRoot 'setup.log') + '"'))
    $uninstaller = Join-Path $path 'unins000.exe'
    $updater = Join-Path $path 'CrabMonUpdater.exe'
    try {
        Invoke-CheckedProcess (Resolve-Path -LiteralPath $Installer).Path $setupArgs
        Test-CrabMonExecutable (Join-Path $path 'CrabMon.exe')
        if ($ExpectUpdater -and -not (Test-Path -LiteralPath $updater -PathType Leaf)) {
            throw 'The installed updater companion is missing.'
        }
        if ($ExpectUpdater) {
            $output = Join-Path $scratchRoot 'updater-output.txt'
            $process = Start-Process -FilePath $updater -ArgumentList '--version' -RedirectStandardOutput $output -WindowStyle Hidden -Wait -PassThru
            if ($process.ExitCode -ne 0 -or (Get-Content -LiteralPath $output -Raw) -notmatch [regex]::Escape("CrabMonUpdater $Version")) {
                throw 'The installed updater version check failed.'
            }
        }
        if (-not (Test-Path -LiteralPath $uninstall)) { throw 'Uninstaller registration is missing.' }
        if (-not (Test-Path -LiteralPath $progId)) { throw 'Optional CrabMon ProgID is missing.' }
        if (-not (Test-Path -LiteralPath $shortcut)) { throw 'Start menu shortcut is missing.' }
        foreach ($extension in @('.gb', '.gbc', '.gba')) {
            $key = Get-Item -LiteralPath "HKCU:\Software\Classes\$extension\OpenWithProgids"
            if ('CrabMon.ROM' -notin $key.GetValueNames()) { throw "Open With is missing for $extension." }
        }
        if ((Get-ItemProperty -LiteralPath $defaultKey -ErrorAction SilentlyContinue).ProgId -ne $defaultBefore) {
            throw 'The optional association changed the default handler.'
        }
        $saved = Join-Path $path 'saved-game-sentinel.sav'
        Set-Content -LiteralPath $saved -Value 'original save'
        Invoke-CheckedProcess (Resolve-Path -LiteralPath $Installer).Path $setupArgs
        if ((Get-Content -LiteralPath $saved) -ne 'original save') { throw 'Reinstallation removed saved data.' }
    } finally {
        if (Test-Path -LiteralPath $uninstaller) {
            Invoke-CheckedProcess $uninstaller @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART')
        }
    }
    if ((Test-Path -LiteralPath $uninstall) -or (Test-Path -LiteralPath $progId) -or (Test-Path -LiteralPath $shortcut) -or (Test-Path -LiteralPath (Join-Path $path 'CrabMon.exe')) -or (Test-Path -LiteralPath $updater)) {
        throw 'Uninstallation left application files or registration.'
    }
    if ((Get-Content -LiteralPath $saved) -ne 'original save') { throw 'Uninstallation removed saved data.' }
}
