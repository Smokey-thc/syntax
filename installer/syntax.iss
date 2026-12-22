; Installer für Syntax und syntax-check. Enthält Syntax nicht, sondern holt sich immer die neueste Version von der Website:
; version.json sagt welche, Syntax-<Version>.zip ist das Paket. Für ein Update bleibt der Installer also, wie er ist.
; Bauen (nur nach Änderungen hier): powershell -File installer\bauen.ps1 -Installer
; Installiert nur für den angemeldeten Benutzer, darum ohne Admin-Rechte.
; zum Testen neben einem echten Syntax: ISCC /DName=SyntaxTest
#ifndef Name
  #define Name "Syntax"
#endif
; zum Testen: ISCC /DSeite=http://127.0.0.1:8123
#ifndef Seite
  #define Seite "https://syntax-editor.app"
#endif

[Setup]
AppId={{7B0C2B0E-5E0B-4C1A-9A57-3D2F6A3E51C4}{#Name == "Syntax" ? "" : Name}
AppName={#Name}
AppVerName=Syntax
AppPublisher=Smokey-thc
AppPublisherURL=https://syntax-editor.app
VersionInfoVersion=2.0.0
PrivilegesRequired=lowest
DefaultDirName={autopf}\{#Name}
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DisableWelcomePage=no
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
ShowLanguageDialog=no
; laufende .exe werden in Beiseite() umbenannt, nichts muss beendet werden
CloseApplications=no
ChangesEnvironment=yes
; .zip kann nur "full"
ArchiveExtraction=full
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern dark hidebevels
WizardBackColor=#1b1512
WizardImageFile=
WizardSmallImageFile=
SetupIconFile=syntax.ico
UninstallDisplayIcon={app}\Syntax.exe
UninstallDisplayName={#Name}
OutputDir=..\target\installer
OutputBaseFilename={#Name}-Setup

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "de"; MessagesFile: "compiler:Languages\German.isl"

[CustomMessages]
de.Zeile=Der Code-Editor, der Fehler in deinem Rust-Code findet und erklärt.
en.Zeile=The code editor that finds and explains errors in your Rust code.
de.Desktop=Verknüpfung auf dem Desktop
en.Desktop=Shortcut on the desktop
de.Pfad=syntax-check in jedem Terminal nutzbar machen
en.Pfad=Make syntax-check available in every terminal
de.Zustand0=aus
en.Zustand0=off
de.Zustand1=an
en.Zustand1=on
de.Laeuft=Syntax wird installiert …
en.Laeuft=Installing Syntax …
de.Laedt=Die neueste Version wird geladen …
en.Laedt=Downloading the latest version …
de.Ladefehler=Syntax konnte nicht geladen werden. Bist du mit dem Internet verbunden?
en.Ladefehler=Syntax could not be downloaded. Are you connected to the internet?
de.Fertig=Syntax ist installiert.
en.Fertig=Syntax is installed.
de.Rust=Rust fehlt noch auf diesem PC. Ohne Rust findet Syntax keine Compiler-Fehler. Du bekommst es auf rustup.rs.
en.Rust=Rust is not installed on this PC yet. Without it Syntax cannot find compiler errors. Get it at rustup.rs.
de.Los=Du findest Syntax im Startmenü.
en.Los=You will find Syntax in the Start menu.
de.Offen=Syntax oder syntax-check läuft noch, vielleicht auch als MCP-Server in Claude Code oder Codex.%n%nBitte schließe die Programme und versuche es dann noch einmal.
en.Offen=Syntax or syntax-check is still running, maybe as an MCP server in Claude Code or Codex.%n%nPlease close these programs and try again.

[Files]
Source: "bilder\*.png"; Flags: dontcopy
; aus dem geladenen Paket, siehe Holen()
Source: "{tmp}\paket\Syntax.exe"; DestDir: "{app}"; Flags: external ignoreversion; BeforeInstall: Beiseite('Syntax.exe')
Source: "{tmp}\paket\syntax-check.exe"; DestDir: "{app}"; Flags: external ignoreversion; BeforeInstall: Beiseite('syntax-check.exe')
Source: "{tmp}\paket\LICENSE.md"; DestDir: "{app}"; Flags: external ignoreversion

[Icons]
Name: "{autoprograms}\{#Name}"; Filename: "{app}\Syntax.exe"
Name: "{autodesktop}\{#Name}"; Filename: "{app}\Syntax.exe"; Check: WillDesktop

[Registry]
Root: HKCU; Subkey: "Environment"; ValueType: expandsz; ValueName: "Path"; ValueData: "{olddata};{app}"; Check: PfadFehlt

[UninstallDelete]
Type: files; Name: "{app}\*.alt"
Type: dirifempty; Name: "{app}"

[Code]
const
  BREITE = 560;
  HOEHE = 400;

var
  Zeile, Hinweis: TNewStaticText;
  DesktopHaken, PfadHaken: TBitmapButton;
  DesktopText, PfadText: TNewStaticText;
  WillDesktopIcon, WillPfad: Boolean;
  Installieren, Starten, Schliessen: TBitmapButton;
  Spur, Balken: TBitmapImage;
  Version: String;
  Laedt, Abbruch, Geholt: Boolean;

function DwmSetWindowAttribute(Fenster: HWND; Was: DWORD; var Wert: DWORD; Groesse: DWORD): Integer;
  external 'DwmSetWindowAttribute@dwmapi.dll stdcall delayload';

function WillDesktop: Boolean;
begin
  Result := WillDesktopIcon;
end;

function Umgeben(Pfad: String): String;
begin
  Result := ';' + Lowercase(Pfad) + ';';
end;

function InPfad(Ordner: String): Boolean;
var
  Alt: String;
begin
  Result := RegQueryStringValue(HKCU, 'Environment', 'Path', Alt) and (Pos(Umgeben(Ordner), Umgeben(Alt)) > 0);
end;

function PfadFehlt: Boolean;
begin
  Result := WillPfad and not InPfad(ExpandConstant('{app}'));
end;

{ Eine laufende .exe lässt sich nicht überschreiben, aber umbenennen. So stört weder ein offenes Syntax
  noch ein MCP-Server beim Update; die alte Datei verschwindet beim nächsten Mal. }
procedure Beiseite(Name: String);
var
  Exe: String;
  I: Integer;
begin
  Exe := ExpandConstant('{app}\') + Name;
  if not FileExists(Exe) then
    exit;
  { was nicht mehr läuft, lässt sich löschen; sonst den nächsten freien Namen nehmen }
  for I := 1 to 9 do
    DeleteFile(Exe + '.' + IntToStr(I) + '.alt');
  for I := 1 to 9 do
    if RenameFile(Exe, Exe + '.' + IntToStr(I) + '.alt') then
      exit;
end;

procedure Farbe(Fenster: HWND);
var
  Wert: DWORD;
begin
  { Titelleiste in der Farbe des Fensters (Windows 11, sonst ohne Wirkung) }
  Wert := $12151B;
  try
    DwmSetWindowAttribute(Fenster, 35, Wert, 4);
  except
  end;
end;

procedure Bild(Name: String; Ziel: TPngImage);
begin
  if not FileExists(ExpandConstant('{tmp}\') + Name) then
    ExtractTemporaryFile(Name);
  Ziel.LoadFromFile(ExpandConstant('{tmp}\') + Name);
end;

function NeuesBild(Name: String; X, Y, B, H: Integer): TBitmapImage;
begin
  Result := TBitmapImage.Create(WizardForm);
  Result.Parent := WizardForm;
  Result.SetBounds(ScaleX(X), ScaleY(Y), ScaleX(B), ScaleY(H));
  Result.Stretch := True;
  Bild(Name, Result.PngImage);
end;

function NeuerKnopf(Name, Text: String; X, Y, B: Integer; Klick: TNotifyEvent): TBitmapButton;
begin
  Result := TBitmapButton.Create(WizardForm);
  Result.Parent := WizardForm;
  Result.SetBounds(ScaleX(X), ScaleY(Y), ScaleX(B), ScaleY(44));
  Result.Stretch := True;
  Result.Caption := Text;
  Result.OnClick := Klick;
  Bild(Name + '-' + ActiveLanguage + '.png', Result.PngImage);
end;

function NeuerText(Text: String; Y, H, Groesse: Integer): TNewStaticText;
begin
  Result := TNewStaticText.Create(WizardForm);
  Result.Parent := WizardForm;
  Result.AutoSize := False;
  Result.WordWrap := True;
  Result.Alignment := taCenter;
  Result.Font.Name := 'Segoe UI';
  Result.Font.Size := Groesse;
  Result.SetBounds(ScaleX(50), ScaleY(Y), ScaleX(BREITE - 100), ScaleY(H));
  Result.Caption := Text;
end;

procedure HakenZeigen;
begin
  { Der Zustand steht auch im Text, damit Vorleseprogramme ihn kennen }
  if WillDesktopIcon then Bild('haken-an.png', DesktopHaken.PngImage) else Bild('haken-aus.png', DesktopHaken.PngImage);
  if WillPfad then Bild('haken-an.png', PfadHaken.PngImage) else Bild('haken-aus.png', PfadHaken.PngImage);
  DesktopHaken.Caption := FmtMessage('%1: %2', [CustomMessage('Desktop'), CustomMessage('Zustand' + IntToStr(Ord(WillDesktopIcon)))]);
  PfadHaken.Caption := FmtMessage('%1: %2', [CustomMessage('Pfad'), CustomMessage('Zustand' + IntToStr(Ord(WillPfad)))]);
end;

procedure HakenKlick(Sender: TObject);
begin
  if (Sender = DesktopHaken) or (Sender = DesktopText) then
    WillDesktopIcon := not WillDesktopIcon
  else
    WillPfad := not WillPfad;
  HakenZeigen;
end;

function NeuerHaken(Y: Integer): TBitmapButton;
begin
  Result := TBitmapButton.Create(WizardForm);
  Result.Parent := WizardForm;
  Result.SetBounds(ScaleX(140), ScaleY(Y), ScaleX(20), ScaleY(20));
  Result.Stretch := True;
  Result.OnClick := @HakenKlick;
end;

function HakenText(Text: String; Y: Integer): TNewStaticText;
begin
  Result := NeuerText(Text, Y + 1, 20, 9);
  Result.Alignment := taLeftJustify;
  Result.Left := ScaleX(168);
  Result.Width := ScaleX(BREITE - 208);
  Result.OnClick := @HakenKlick;
end;

{ Nicht ausblenden: eine stille Installation, also jedes Update, bricht ab, wenn "Weiter" unsichtbar ist }
procedure AusDemBild(Knopf: TNewButton);
begin
  Knopf.Anchors := [akLeft, akTop];
  Knopf.Top := ScaleY(HOEHE + 200);
  Knopf.TabStop := False;
end;

procedure InstallierenKlick(Sender: TObject);
begin
  WizardForm.NextButton.OnClick(WizardForm.NextButton);
end;

procedure StartenKlick(Sender: TObject);
var
  Code: Integer;
begin
  Exec(ExpandConstant('{app}\Syntax.exe'), '', ExpandConstant('{app}'), SW_SHOWNORMAL, ewNoWait, Code);
  WizardForm.NextButton.OnClick(WizardForm.NextButton);
end;

procedure InitializeWizard;
var
  Titel: TNewStaticText;
begin
  { Die normalen Seiten laufen unsichtbar weiter, zu sehen ist nur unsere Oberfläche }
  WizardForm.OuterNotebook.Hide;
  WizardForm.ClientWidth := ScaleX(BREITE);
  WizardForm.ClientHeight := ScaleY(HOEHE);
  WizardForm.Position := poScreenCenter;
  AusDemBild(WizardForm.NextButton);
  AusDemBild(WizardForm.BackButton);
  AusDemBild(WizardForm.CancelButton);
  Farbe(WizardForm.Handle);

  NeuesBild('logo.png', (BREITE - 96) div 2, 28, 96, 96);
  Titel := NeuerText('Syntax', 128, 48, 24);
  Titel.Font.Name := 'Segoe UI Semibold';
  Zeile := NeuerText(CustomMessage('Zeile'), 182, 24, 10);
  Hinweis := NeuerText('', 216, 60, 9);
  DesktopHaken := NeuerHaken(224);
  DesktopText := HakenText(CustomMessage('Desktop'), 224);
  PfadHaken := NeuerHaken(254);
  PfadText := HakenText(CustomMessage('Pfad'), 254);
  WillDesktopIcon := True;
  WillPfad := True;
  { Update: nichts wieder anlegen, was der Nutzer nicht wollte oder gelöscht hat }
  if FileExists(AddBackslash(WizardDirValue) + 'unins000.exe') then begin
    WillDesktopIcon := FileExists(ExpandConstant('{autodesktop}\{#Name}.lnk'));
    WillPfad := InPfad(WizardDirValue);
  end;
  HakenZeigen;
  Installieren := NeuerKnopf('installieren', SetupMessage(msgButtonInstall), (BREITE - 220) div 2, 306, 220, @InstallierenKlick);
  Spur := NeuesBild('spur.png', 80, 236, BREITE - 160, 6);
  Balken := NeuesBild('balken.png', 80, 236, 0, 6);
  Starten := NeuerKnopf('starten', 'Start', (BREITE - 220 - 12 - 130) div 2, 306, 220, @StartenKlick);
  Schliessen := NeuerKnopf('schliessen', SetupMessage(msgButtonFinish), (BREITE + 220 + 12 - 130) div 2, 306, 130, @InstallierenKlick);
end;

{ "name":"wert" aus version.json; nur Zeichen aus `Erlaubt`, denn der Wert landet in Adresse und Dateiname }
function Feld(Json, Name, Erlaubt: String): String;
var
  I: Integer;
begin
  Result := '';
  I := Pos('"' + Name + '":"', Json);
  if I = 0 then
    exit;
  I := I + Length(Name) + 4;
  while (I <= Length(Json)) and (Json[I] <> '"') do begin
    if Pos(Json[I], Erlaubt) = 0 then begin
      Result := '';
      exit;
    end;
    Result := Result + Json[I];
    I := I + 1;
  end;
end;

procedure Fortschritt(Stand, Ganz: Int64);
begin
  if Ganz > 0 then
    Balken.Width := Round(Spur.Width * (Stand * 1.0 / Ganz));
end;

function BeimLaden(const Url, Datei: String; const Stand, Ganz: Int64): Boolean;
begin
  if Datei = 'paket.zip' then
    Fortschritt(Stand, Ganz);
  Result := not Abbruch;
end;

procedure Holen;
var
  Text: AnsiString;
  Json, Summe: String;
begin
  DownloadTemporaryFile('{#Seite}/version.json', 'version.json', '', @BeimLaden);
  if not LoadStringFromFile(ExpandConstant('{tmp}\version.json'), Text) then
    RaiseException('version.json');
  Json := String(Text);
  StringChangeEx(Json, ' ', '', True);
  Version := Feld(Json, 'version', '0123456789.');
  Summe := Feld(Json, 'paket', '0123456789abcdef');
  if (Version = '') or (Length(Summe) <> 64) then
    RaiseException('version.json');
  { lädt und bricht ab, wenn die Prüfsumme nicht passt }
  DownloadTemporaryFile('{#Seite}/Syntax-' + Version + '.zip', 'paket.zip', Summe, @BeimLaden);
  ExtractArchive(ExpandConstant('{tmp}\paket.zip'), ExpandConstant('{tmp}\paket'), '', True, nil);
end;

{ Alle Bedienelemente der Startseite; beim Laden machen sie dem Balken Platz }
procedure StartSeite(An: Boolean);
begin
  DesktopHaken.Visible := An;
  DesktopText.Visible := An;
  PfadHaken.Visible := An;
  PfadText.Visible := An;
  Installieren.Visible := An;
end;

function HolenMitAnzeige: Boolean;
begin
  Result := Geholt;
  while not Result do begin
    StartSeite(False);
    Zeile.Caption := CustomMessage('Laedt');
    Balken.Width := 0;
    Spur.Visible := True;
    Balken.Visible := True;
    Laedt := True;
    Abbruch := False;
    try
      Holen;
      Result := True;
    except
      Log('Laden: ' + GetExceptionMessage);
      if not Abbruch then
        if SuppressibleMsgBox(CustomMessage('Ladefehler') + #13#10#13#10 + GetExceptionMessage, mbError, MB_RETRYCANCEL, IDCANCEL) = IDRETRY then begin
          Laedt := False;
          continue;
        end;
    end;
    Laedt := False;
    if not Result then begin
      Spur.Visible := False;
      Balken.Visible := False;
      Zeile.Caption := CustomMessage('Zeile');
      StartSeite(True);
      exit;
    end;
  end;
  Geholt := True;
end;

function NextButtonClick(Seite: Integer): Boolean;
begin
  Result := (Seite <> wpWelcome) or (not Laedt and HolenMitAnzeige);
end;

{ Fenster beim Laden geschlossen: erst das Laden abbrechen }
procedure CancelButtonClick(Seite: Integer; var Cancel, Confirm: Boolean);
begin
  if Laedt then begin
    Abbruch := True;
    Cancel := False;
  end;
end;

procedure NeuStarten;
var
  Ordner: String;
  Code: Integer;
begin
  { Update aus Syntax heraus: danach mit demselben Projekt weiter }
  Ordner := ExpandConstant('{param:ORDNER|}');
  if Ordner <> '' then
    Ordner := '"' + RemoveBackslashUnlessRoot(Ordner) + '"';
  if Copy(Ordner, Length(Ordner) - 1, 2) = '\"' then
    Ordner := ''; { "C:\" würde Windows als offenes Anführungszeichen lesen }
  Exec(ExpandConstant('{app}\Syntax.exe'), Ordner, '', SW_SHOWNORMAL, ewNoWait, Code);
end;

function RustFehlt: Boolean;
begin
  Result := not FileExists(ExpandConstant('{%USERPROFILE}\.cargo\bin\cargo.exe')) and (FileSearch('cargo.exe', GetEnv('PATH')) = '');
end;

procedure CurPageChanged(Seite: Integer);
begin
  StartSeite(Seite = wpWelcome);
  Spur.Visible := (Seite = wpPreparing) or (Seite = wpInstalling);
  Balken.Visible := Spur.Visible;
  Starten.Visible := Seite = wpFinished;
  Schliessen.Visible := Seite = wpFinished;
  Hinweis.Visible := Seite = wpFinished;
  if Seite = wpWelcome then
    WizardForm.ActiveControl := Installieren
  else if Spur.Visible then
    Zeile.Caption := CustomMessage('Laeuft')
  else if Seite = wpFinished then begin
    Zeile.Caption := CustomMessage('Fertig');
    if RustFehlt then
      Hinweis.Caption := CustomMessage('Rust')
    else
      Hinweis.Caption := CustomMessage('Los');
    WizardForm.ActiveControl := Starten;
  end;
end;

procedure CurStepChanged(Schritt: TSetupStep);
begin
  if Schritt <> ssPostInstall then
    exit;
  { löscht nur, was nicht mehr läuft; der Rest geht beim nächsten Update }
  DelTree(ExpandConstant('{app}\*.alt'), False, True, False);
  { die Version steht erst nach dem Laden fest: für die Liste der installierten Apps }
  RegWriteStringValue(HKCU, ExpandConstant('Software\Microsoft\Windows\CurrentVersion\Uninstall\{#SetupSetting("AppId")}_is1'), 'DisplayVersion', Version);
end;

procedure CurInstallProgressChanged(Stand, Ganz: Integer);
begin
  Fortschritt(Stand, Ganz);
end;

{ Abgebrochen, bevor die neue .exe da war: die beiseitegelegte zurückholen }
procedure DeinitializeSetup;
var
  Name: String;
  I, K: Integer;
begin
  if WizardForm = nil then
    exit;
  for K := 0 to 1 do begin
    if K = 0 then Name := 'Syntax.exe' else Name := 'syntax-check.exe';
    try
      Name := ExpandConstant('{app}\') + Name;
    except
      exit; { noch gar kein Ordner gewählt }
    end;
    for I := 9 downto 1 do
      if not FileExists(Name) then
        RenameFile(Name + '.' + IntToStr(I) + '.alt', Name);
  end;
  if ExpandConstant('{param:NEUSTART|}') = '1' then
    NeuStarten;
end;

function NochOffen: Boolean;
var
  F: TFindRec;
  Datei: TFileStream;
begin
  Result := False;
  if not FindFirst(ExpandConstant('{app}\Syntax*'), F) then
    exit;
  try
    repeat
      try
        { Eine laufende .exe lässt sich nicht zum Schreiben öffnen. $40 = fmShareDenyNone: ein Virenscanner,
          der gerade mitliest, zählt nicht als laufend }
        Datei := TFileStream.Create(ExpandConstant('{app}\') + F.Name, fmOpenReadWrite or $40);
        Datei.Free;
      except
        Result := True;
      end;
    until not FindNext(F);
  finally
    FindClose(F);
  end;
end;

{ Sonst blieben die laufenden .exe still liegen }
function InitializeUninstall: Boolean;
begin
  Result := True;
  while Result and NochOffen do
    Result := SuppressibleMsgBox(CustomMessage('Offen'), mbError, MB_RETRYCANCEL, IDCANCEL) = IDRETRY;
end;

procedure InitializeUninstallProgressForm;
begin
  Farbe(UninstallProgressForm.Handle);
end;

procedure CurUninstallStepChanged(Schritt: TUninstallStep);
var
  Alt, Weg: String;
  I: Integer;
begin
  if (Schritt <> usUninstall) or not RegQueryStringValue(HKCU, 'Environment', 'Path', Alt) then
    exit;
  { nur unseren Eintrag entfernen, der Rest bleibt Zeichen für Zeichen gleich }
  Weg := ';' + ExpandConstant('{app}');
  I := Pos(Lowercase(Weg) + ';', Lowercase(Alt) + ';');
  if I > 0 then begin
    Delete(Alt, I, Length(Weg));
    RegWriteExpandStringValue(HKCU, 'Environment', 'Path', Alt);
  end;
end;
