# Called by the build for the app and the installer.
# Signs only when SIGN_CERT_THUMBPRINT names a code-signing certificate in the Windows certificate store.
param(
    [Parameter(Mandatory = $true)]
    [string]$FilePath
)
$ErrorActionPreference = 'Stop'

if (-not $env:SIGN_CERT_THUMBPRINT) {
    Write-Host 'Not signing: SIGN_CERT_THUMBPRINT is not set.'
    exit 0
}

$thumbprint = $env:SIGN_CERT_THUMBPRINT -replace '\s', ''
$certificate = Get-ChildItem Cert:\CurrentUser\My, Cert:\LocalMachine\My -CodeSigningCert |
    Where-Object Thumbprint -eq $thumbprint | Select-Object -First 1
if (-not $certificate) { throw "No code-signing certificate with thumbprint $thumbprint was found." }

$timestamp = if ($env:SIGN_TIMESTAMP_URL) { $env:SIGN_TIMESTAMP_URL } else { 'http://timestamp.digicert.com' }
$result = Set-AuthenticodeSignature -FilePath $FilePath -Certificate $certificate -HashAlgorithm SHA256 -TimestampServer $timestamp
if ($result.Status -ne 'Valid') { throw "Signing $FilePath failed: $($result.Status) $($result.StatusMessage)" }
Write-Host "Signed: $FilePath"
