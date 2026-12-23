# Baut aus den Plugins in diesem Ordner das Verzeichnis target\plugins\index.json.
#   -Server name@rechner   danach alles auf den Webserver legen, ab dann kann jedes Syntax sie laden
# Etwas an einem Plugin geändert? Dann dort "version" um eins erhöhen, sonst merkt Syntax nichts davon.
param([string]$Server, [string]$Ordner = 'syntax-website/site')
$ErrorActionPreference = 'Stop'
$aus = "$(Split-Path $PSScriptRoot)\target\plugins"
New-Item -ItemType Directory -Force $aus | Out-Null
$dateien = Get-ChildItem $PSScriptRoot -Filter *.json
# noch kein Verzeichnis auf dem Server: dann gibt es nichts zu vergleichen
$alt = try { @(Invoke-RestMethod 'https://syntax-editor.app/plugins/index.json' | ForEach-Object { $_ }) } catch { @() }
$liste = foreach ($d in $dateien) {
    $p = [IO.File]::ReadAllText($d.FullName) | ConvertFrom-Json
    $summe = (Get-FileHash $d.FullName -Algorithm SHA256).Hash.ToLower()
    $online = $alt | Where-Object { $_.datei -eq $d.Name }
    if ($online -and $online.sha256 -ne $summe -and $online.version -ge $p.version) { throw "$($d.Name) ist geändert, aber version ist noch $($p.version)" }
    [ordered]@{ format = $p.format; version = $p.version; name = $p.name; info = $p.info; info_en = $p.info_en; icon = $p.icon; farbe = $p.farbe
        endungen = @($p.endungen); datei = $d.Name; groesse = $d.Length; sha256 = $summe }
}
[IO.File]::WriteAllText("$aus\index.json", (ConvertTo-Json @($liste) -Depth 4) + "`n")
"Fertig: $aus\index.json ($($dateien.Count) Plugins)"

if ($Server) {
    ssh $Server "mkdir -p '$Ordner/plugins'"
    if ($LASTEXITCODE) { throw 'Server nicht erreichbar' }
    # index.json zuletzt: vorher sucht niemand nach den neuen Dateien
    foreach ($d in @($dateien.FullName) + "$aus\index.json") {
        $ziel = "$Ordner/plugins/$(Split-Path $d -Leaf)"
        scp -q $d "${Server}:$ziel.neu"
        if ($LASTEXITCODE) { throw "$ziel konnte nicht hochgeladen werden" }
        ssh $Server "chmod 644 '$ziel.neu' && mv '$ziel.neu' '$ziel'"
        if ($LASTEXITCODE) { throw "$ziel konnte nicht hochgeladen werden" }
    }
    'Hochgeladen: die Plugins sind online'
}
