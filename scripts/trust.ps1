<#
Imports senseide.cer so Windows trusts SenseiDE's self-signed signature: the app
then shows "gregstein" instead of "Unknown publisher" and SmartScreen is milder.
Needs admin, because it writes to the machine's certificate stores. Undo by
removing the cert from those two stores in certlm.msc.
#>
$ErrorActionPreference = "Stop"
$cer = "$PSScriptRoot\..\senseide.cer"
if (-not (Test-Path $cer)) { throw "senseide.cer not found next to the repo root." }
if (-not ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
        ).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    Start-Process pwsh -Verb RunAs -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`""
    return
}
Import-Certificate -FilePath $cer -CertStoreLocation Cert:\LocalMachine\Root | Out-Null
Import-Certificate -FilePath $cer -CertStoreLocation Cert:\LocalMachine\TrustedPublisher | Out-Null
Write-Host "Trusted. SenseiDE will now show publisher 'gregstein'."
