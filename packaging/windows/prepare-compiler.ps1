param([Parameter(Mandatory)][string]$ToolDir)
$ErrorActionPreference = 'Stop'

$ToolDir = [IO.Path]::GetFullPath($ToolDir)
New-Item -ItemType Directory -Force -Path $ToolDir | Out-Null
$download = Join-Path $ToolDir 'innosetup-7.1.1-x64.exe'
$uri = 'https://github.com/jrsoftware/issrc/releases/download/is-7_1_1/innosetup-7.1.1-x64.exe'
$expected = '8a5a6711c3766a6e5fb74f280ba0e3551e719ce94538d901fdbd1f8f9920b3f0'

if (-not (Test-Path -LiteralPath $download -PathType Leaf)) {
    Invoke-WebRequest -Uri $uri -OutFile $download
}
if ((Get-FileHash -LiteralPath $download -Algorithm SHA256).Hash -ne $expected) {
    throw 'The pinned Inno Setup installer SHA-256 does not match.'
}
$signature = Get-AuthenticodeSignature -LiteralPath $download
if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.GetNameInfo('SimpleName', $false) -ne 'Pyrsys B.V.') {
    throw 'The pinned Inno Setup installer does not have the expected Authenticode identity.'
}

$destination = Join-Path $ToolDir 'inno'
$process = Start-Process -FilePath $download -ArgumentList @(
    '/PORTABLE=1', '/CURRENTUSER', '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', ('/DIR="' + $destination + '"')
) -WindowStyle Hidden -Wait -PassThru
if ($process.ExitCode -ne 0) {
    throw "Inno Setup portable extraction exited with $($process.ExitCode)."
}
(Get-Item -LiteralPath (Join-Path $destination 'ISCC.exe')).FullName
