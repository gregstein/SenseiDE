<#
Signs senseide.exe with a self-signed code-signing certificate.

A self-signed signature gives the app a stable publisher identity and an intact
Authenticode signature, but it does NOT clear Microsoft SmartScreen on its own:
SmartScreen trusts a file by reputation (an OV/EV certificate from a public CA,
plus downloads over time), and a self-signed certificate has none. On a machine
that has imported senseide.cer into its Trusted Root and Trusted Publishers
stores, Windows shows "gregstein" instead of "Unknown publisher" and the
SmartScreen prompt is milder. Full details in docs/SIGNING.md.

Usage:  pwsh -File scripts/sign.ps1 [-Exe <path>]
#>
param(
    [string]$Exe = "$PSScriptRoot\..\target\release\senseide.exe",
    [string]$Subject = "SenseiDE (gregstein)"
)
$ErrorActionPreference = "Stop"
$Exe = (Resolve-Path $Exe).Path

# Reuse the code-signing cert if it already exists, otherwise make one good for 5 years.
$cert = Get-ChildItem Cert:\CurrentUser\My |
    Where-Object { $_.Subject -eq "CN=$Subject" -and $_.HasPrivateKey -and $_.NotAfter -gt (Get-Date) } |
    Select-Object -First 1
if (-not $cert) {
    Write-Host "Creating self-signed code-signing certificate: CN=$Subject"
    $cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject "CN=$Subject" `
        -CertStoreLocation Cert:\CurrentUser\My -KeyExportPolicy Exportable `
        -KeySpec Signature -KeyUsage DigitalSignature -KeyLength 3072 `
        -HashAlgorithm SHA256 -NotAfter (Get-Date).AddYears(5)
}
Write-Host "Thumbprint: $($cert.Thumbprint)"

# Export the public certificate so users can trust it (no private key, safe to commit).
$cer = "$PSScriptRoot\..\senseide.cer"
Export-Certificate -Cert $cert -FilePath $cer -Force | Out-Null
Write-Host "Public cert: $cer"

# Sign with SHA256; add an RFC3161 timestamp so the signature outlives the cert.
$signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" |
    Sort-Object FullName -Descending | Select-Object -First 1
if (-not $signtool) { throw "signtool.exe not found (install the Windows SDK)." }

$args = @("sign", "/sha1", $cert.Thumbprint, "/fd", "SHA256", "/d", "SenseiDE")
try {
    & $signtool.FullName @args "/tr" "http://timestamp.digicert.com" "/td" "SHA256" $Exe
} catch {
    Write-Warning "Timestamping failed (offline?); signing without a timestamp."
    & $signtool.FullName @args $Exe
}
& $signtool.FullName verify /pa /v $Exe
