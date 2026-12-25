param(
    [Parameter(Mandatory = $true)]
    [string]$FilePath
)

$ErrorActionPreference = 'Stop'

if (-not $env:SIGNING_PFX_PATH -or -not (Test-Path $env:SIGNING_PFX_PATH)) {
    throw "SIGNING_PFX_PATH is missing or does not exist: $($env:SIGNING_PFX_PATH)"
}
if (-not $env:SIGNING_CERT_PASSWORD) {
    throw 'SIGNING_CERT_PASSWORD is not set'
}

$candidates = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin" -Recurse -Filter signtool.exe |
    Sort-Object FullName -Descending |
    Select-Object -ExpandProperty FullName
$signtool = $candidates | Where-Object { $_ -match '\\x64\\signtool\.exe$' } | Select-Object -First 1
if (-not $signtool) {
    $signtool = $candidates | Select-Object -First 1
}
if (-not $signtool) {
    throw 'signtool.exe not found under Windows Kits\10\bin'
}

& $signtool sign /f $env:SIGNING_PFX_PATH /p $env:SIGNING_CERT_PASSWORD /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 $FilePath
if ($LASTEXITCODE -ne 0) {
    exit $LASTEXITCODE
}
