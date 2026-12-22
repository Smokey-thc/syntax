# Baut ein Update: Syntax-<Version>.zip und version.json in target\installer.
#   -Server name@rechner   danach gleich auf den Webserver legen, ab dann bietet jedes laufende Syntax das Update an
#   -Installer             auch Syntax-Setup.exe neu bauen. Nur nötig, wenn sich syntax.iss geändert hat: der Installer lädt
#                          sich immer das neueste Paket. Braucht Inno Setup 6: winget install JRSoftware.InnoSetup
param([switch]$Installer, [string]$Server, [string]$Ordner = 'syntax-website/site')
$ErrorActionPreference = 'Stop'
$wurzel = Split-Path $PSScriptRoot
$aus = "$wurzel\target\installer"
$iscc = "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" | Where-Object { Test-Path $_ } | Select-Object -First 1
if ($Installer -and -not $iscc) { throw 'Inno Setup 6 fehlt: winget install JRSoftware.InnoSetup' }

# Eigener Zielordner: diese Flags sollen den normalen Build nicht jedes Mal neu bauen lassen.
# --remap-path-prefix: sonst stehen Pfade mit dem Windows-Benutzernamen in der .exe
$env:CARGO_TARGET_DIR = "$wurzel\target\installer"
$env:CARGO_ENCODED_RUSTFLAGS = @('-Ctarget-feature=+crt-static', "--remap-path-prefix=$wurzel=syntax", "--remap-path-prefix=$env:USERPROFILE=~", '-Clink-arg=/PDBALTPATH:%_PDB%') -join [char]0x1f
try {
    cargo build --release --manifest-path "$wurzel\Cargo.toml"
    if ($LASTEXITCODE) { throw 'cargo build ist gescheitert' }
} finally {
    Remove-Item Env:CARGO_TARGET_DIR, Env:CARGO_ENCODED_RUSTFLAGS
}
foreach ($exe in 'syntax.exe', 'syntax-check.exe') {
    $text = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes("$wurzel\target\installer\release\$exe"))
    if ($text -match "Users[\\/]+$([regex]::Escape($env:USERNAME))") { throw "$exe enthält noch einen Pfad mit deinem Benutzernamen" }
}
$version = [regex]::Match((Get-Content "$wurzel\Cargo.toml" -Raw), '(?m)^version = "([^"]+)"').Groups[1].Value
$zip = "$aus\Syntax-$version.zip"
$paket = "$aus\paket"
New-Item -ItemType Directory -Force $paket | Out-Null
Copy-Item "$aus\release\syntax.exe" "$paket\Syntax.exe"
Copy-Item "$aus\release\syntax-check.exe", "$wurzel\LICENSE.md" $paket
Compress-Archive "$paket\Syntax.exe", "$paket\syntax-check.exe", "$paket\LICENSE.md" $zip -CompressionLevel Optimal -Force

$setup = "$aus\Syntax-Setup.exe"
if ($Installer) {
    & $iscc /Qp "$PSScriptRoot\syntax.iss"
    if ($LASTEXITCODE) { throw 'Inno Setup ist gescheitert' }
    $setupSumme = (Get-FileHash $setup -Algorithm SHA256).Hash.ToLower()
} else {
    # der Installer auf der Website bleibt: seine Prüfsumme übernehmen
    $setupSumme = (Invoke-RestMethod 'https://syntax-editor.app/version.json').sha256
}

# sha256: der Installer, den Syntax für ein Update startet. paket: das .zip, das der Installer dann lädt.
$summe = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
[IO.File]::WriteAllText("$aus\version.json", "{`"version`":`"$version`",`"sha256`":`"$setupSumme`",`"paket`":`"$summe`"}`n")
"Fertig: $zip"

if ($Server) {
    # version.json zuletzt und in einem Schritt: vorher weiß niemand von der neuen Version
    $dateien = @($zip) + @(if ($Installer) { $setup })
    foreach ($d in $dateien + "$aus\version.json") {
        $name = Split-Path $d -Leaf
        scp -q $d "${Server}:$Ordner/$name.neu"
        if ($LASTEXITCODE) { throw "$name konnte nicht hochgeladen werden" }
        ssh $Server "chmod 644 '$Ordner/$name.neu' && mv '$Ordner/$name.neu' '$Ordner/$name'"
        if ($LASTEXITCODE) { throw "$name konnte nicht hochgeladen werden" }
    }
    "Hochgeladen: Version $version ist online"
}
