param(
  [string]$Version = "0.2.0-beta.5",
  [string]$OutDir = "dist"
)
$ErrorActionPreference = "Stop"

# Convertir versión semver/prerelease a formato MSIX/APPX (4 enteros: major.minor.patch.rev)
$m = [regex]::Match($Version, "^v?(\d+)\.(\d+)\.(\d+)(?:[^\d]+(\d+))?")
if ($m.Success) {
  $rev = if ($m.Groups[4].Success) { $m.Groups[4].Value } else { "0" }
  $pkgVer = "$($m.Groups[1].Value).$($m.Groups[2].Value).$($m.Groups[3].Value).$rev"
} else {
  $pkgVer = "0.2.0.0"
}

$kitBin = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin" -Directory -ErrorAction SilentlyContinue |
  Where-Object { Test-Path (Join-Path $_.FullName "x64\MakeAppx.exe") } |
  Sort-Object Name -Descending | Select-Object -First 1

if (-not $kitBin) {
  throw "No se encontró Windows SDK (MakeAppx.exe / SignTool.exe)."
}

$makeAppx = Join-Path $kitBin.FullName "x64\MakeAppx.exe"
$signTool = Join-Path $kitBin.FullName "x64\SignTool.exe"

$stage = Join-Path $env:TEMP "ainsuca-xbox-stage"
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Path $stage | Out-Null
Copy-Item -Recurse "packaging\xbox\Assets" (Join-Path $stage "Assets")
Copy-Item "packaging\xbox\AppxManifest.xml" (Join-Path $stage "AppxManifest.xml")

$manifestPath = Join-Path $stage "AppxManifest.xml"
$xml = Get-Content $manifestPath -Raw
$xml = [regex]::Replace($xml, '(<Identity\b[^>]*\bVersion=")[^"]+"', "`${1}$pkgVer`"")
Set-Content -Path $manifestPath -Value $xml -Encoding UTF8

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$tag = if ($Version.StartsWith("v")) { $Version } else { "v$Version" }
$appxPath = Join-Path $OutDir "Ainsuca-xbox-$tag.appx"
if (Test-Path $appxPath) { Remove-Item -Force $appxPath }

& $makeAppx pack /d $stage /p $appxPath /o
if ($LASTEXITCODE -ne 0) { throw "MakeAppx falló con código $LASTEXITCODE" }

# Certificado autofirmado para sideload en Xbox Dev Mode (o usar secreto PFX en el futuro)
$certPass = ConvertTo-SecureString -String "ainsuca-dev-cert" -Force -AsPlainText
$cert = New-SelfSignedCertificate `
  -Type Custom `
  -Subject "CN=Ainsuca" `
  -KeyUsage DigitalSignature `
  -FriendlyName "Ainsuca Xbox Dev Mode" `
  -CertStoreLocation "Cert:\CurrentUser\My" `
  -TextExtension @("2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}ca=false")

$pfxPath = Join-Path $env:TEMP "ainsuca-xbox-dev.pfx"
$cerPath = Join-Path $OutDir "Ainsuca-xbox-dev.cer"
Export-PfxCertificate -Cert $cert -FilePath $pfxPath -Password $certPass | Out-Null
Export-Certificate -Cert $cert -FilePath $cerPath | Out-Null

& $signTool sign /fd SHA256 /f $pfxPath /p "ainsuca-dev-cert" $appxPath
if ($LASTEXITCODE -ne 0) { throw "SignTool falló con código $LASTEXITCODE" }

Remove-Item -Force $pfxPath -ErrorAction SilentlyContinue
Copy-Item "packaging\xbox\README-XBOX.txt" (Join-Path $OutDir "README-XBOX.txt") -Force

$hash = (Get-FileHash -Algorithm SHA256 $appxPath).Hash.ToLower()
"$hash  $(Split-Path -Leaf $appxPath)" | Set-Content -Path "$appxPath.sha256" -Encoding ASCII

Write-Host "[OK] Paquete Xbox listo: $appxPath (v$pkgVer)"
