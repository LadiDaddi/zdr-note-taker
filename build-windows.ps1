# Builds the Windows installer. Run from the repository root in PowerShell:
#   powershell -ExecutionPolicy Bypass -File .\build-windows.ps1
# To sign, set SIGN_CERT_THUMBPRINT to a code-signing certificate in your Windows certificate store first.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

function Invoke-Step([string]$Name, [scriptblock]$Command) {
    Write-Host "== $Name"
    & $Command
    if ($LASTEXITCODE -ne 0) { throw "$Name failed (exit code $LASTEXITCODE)" }
}

foreach ($tool in 'cargo', 'node', 'pnpm') {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) {
        throw "'$tool' was not found. Install the tools listed in README.md, then open a new PowerShell window."
    }
}

$target = 'x86_64-pc-windows-msvc'
$env:RUSTFLAGS = '-C target-cpu=x86-64-v2 -C control-flow-guard -C target-feature=+crt-static'
$env:NEXT_TELEMETRY_DISABLED = '1'

Push-Location frontend
try {
    Invoke-Step 'Install interface packages' { pnpm install --frozen-lockfile }
    Invoke-Step 'Build app and installer' { pnpm tauri build --target $target --bundles nsis -- --locked }
} finally {
    Pop-Location
}

$installers = Get-ChildItem "target/$target/release/bundle/nsis/*.exe"
$installers | ForEach-Object {
    $hash = (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower()
    "$hash  $($_.Name)" | Set-Content "$($_.FullName).sha256"
    Write-Host "Installer: $($_.FullName)"
    Write-Host "SHA-256:   $hash"
    Write-Host "Signature: $((Get-AuthenticodeSignature $_.FullName).Status)"
}
