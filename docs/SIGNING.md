# Code signing

`senseide.exe` is signed with a **self-signed** code-signing certificate
(`CN=SenseiDE (gregstein)`). Run `scripts/sign.ps1` after a release build to
sign the binary; `senseide.cer` is the matching public certificate.

## What self-signing does and does not do

A self-signed signature gives the app a stable publisher identity and a valid,
timestamped Authenticode signature. It does **not** clear Microsoft SmartScreen.
SmartScreen decides by *reputation*, not by whether a file is signed:

- A file signed with an **EV** certificate from a public CA gets reputation
  immediately.
- A file signed with an **OV** certificate builds reputation as more people
  download it.
- A **self-signed** file has no CA behind it, so it starts at zero reputation
  and Windows also shows "Unknown publisher", because the signing root is not in
  the machine's trust store.

There is no honest way to make SmartScreen skip an unknown binary. The only
real fixes are a purchased certificate or accumulated download reputation.

## Making the warning milder

A user who trusts this project can import the certificate once. After that
Windows shows "gregstein" instead of "Unknown publisher" and the prompt is
weaker:

```powershell
pwsh -File scripts/trust.ps1   # imports senseide.cer (asks for elevation)
```

Or by hand: import `senseide.cer` into **Trusted Root Certification Authorities**
and **Trusted Publishers** for the local machine.

## If you buy a certificate later

Point `scripts/sign.ps1` at the real certificate (`signtool sign /n "<subject>"`
or `/f cert.pfx`). Nothing else changes.
