# Phase 9 – Entdecken, neue Einstellungen, Ton in Themes

Stand: 2026-11-30. **An dein Display habe ich nichts Neues gesendet.** Es gibt keine neuen
Gerätebefehle; alles hier betrifft Oberfläche, Dateien und den PC selbst.

## Was jetzt geht

- **„Entdecken“ statt „Editor“** als zweiter Reiter: Themes aus einem öffentlichen
  GitHub-Repository durchsuchen (Suche, Sortierung, „Nur passend für mein Display“), Vorschau
  und Beschreibung ansehen, mit einem Klick kostenlos herunterladen. Jede Datei wird mit
  SHA-256 und der normalen Theme-Prüfung geprüft, bevor sie in die Bibliothek kommt. Format
  der Liste: [`docs/formats/store.md`](../formats/store.md). Es gibt nichts zu kaufen und kein
  Konto.
- **Der Theme-Editor** öffnet sich über „Theme-Editor“ unten in der Bibliothek und erscheint
  dann als eigener Reiter.
- **Die Wiedergabeliste ist entfernt.** Gespeicherte Wiedergabelisten werden beim Laden
  verworfen.
- **Einstellungen neu**, links eine Navigation wie in Wallpaper Engine:
  - *Allgemein:* Sprache als Auswahlliste, Design (Dunkel, Hell, Wie Windows), mit Windows
    starten, beim Schließen im Infobereich weiterlaufen, hohe Priorität.
  - *Leistung:* höchste Bildrate (10–60 Bilder/s) für Videos, GIFs und Animationen;
    Video-Framework (Media Foundation mit oder ohne Hilfe der Grafikkarte).
  - *Audio:* Lautstärke, Stumm, „Stumm, wenn eine andere Anwendung Ton abspielt“.
  - *Erweitert:* Profile, Datenordner.
  - *Über:* Version, Beschreibung, Links zu GitHub, Fehlermeldung und Lizenz, verwendete
    Bibliotheken und Datenschutz.
- **Ton in Themes:** Im Editor unter der Leinwand lässt sich eine Tondatei (MP3, WAV, M4A, AAC,
  WMA, FLAC, OGG) mit eigener Lautstärke einfügen. Sie läuft in Schleife über die Lautsprecher
  des PCs, solange das Theme auf einem Display gezeigt wird. Format:
  [`docs/formats/detheme.md`](../formats/detheme.md#ton-audio).

- **Eigene Themes teilen, direkt im Programm:** Bibliothek → Theme → „Auf „Entdecken“
  teilen …“. Einmal mit GitHub anmelden (Code im Browser bestätigen), Name, Beschreibung,
  Stichwörter und Lizenz eintragen, Rechte bestätigen, Hochladen. Ein eigener Server
  (`server/` im Theme-Repository) prüft Konto und Datei (nur erlaubte Dateien, Inhalt passt
  zur Endung, Größen, JSON-Schema, Konto mindestens 7 Tage alt, höchstens 3 wartende Themes)
  und hebt sie auf. Im Dashboard des Servers siehst du Vorschau, jedes Bild, Video und jeden
  Ton und alle Texte und kannst freigeben, ablehnen oder sperren. Erst die Freigabe schreibt
  das Theme ins Repository. Den Stand sieht der Nutzer im selben Fenster.
- **JSON-Schema korrigiert:** Zwei Muster für Videodateien waren keine gültigen regulären
  Ausdrücke, und `gdi`, `crop` sowie drei Datumsformate fehlten.

## Testassistent und Farben (Nachtrag)

- **Randbild statt Lineal:** Am Rand des Bereichs, den der Katalog als sichtbar angibt, liegen
  vier farbige Streifen zu je 10 Pixeln (Pink, Gelb, Cyan, Grün), außerhalb ist das Bild weiß.
  Pink überall ganz außen heißt: Der Katalog stimmt. Fehlt Pink, ist mehr abgeschnitten (die
  äußerste Farbe sagt, wie viel); ist Weiß zu sehen, zeigt das Display mehr. Der Assistent
  zeigt jetzt oben eine Vorschau des Testbilds, damit klar ist, worauf man achten soll.
- **Farben kalibrieren nach Auge:** Eigenschaften → Farbausgleich → „Kalibrieren …“. Vier
  Testbilder auf dem Display, die Regler wirken sofort: Gamma (Linien gegen graues Feld),
  Gamma je Farbe (dasselbe in Rot, Grün, Blau), Farbstich an acht Grautönen und Sättigung mit
  dunklen und hellen Stufen. Neu ist Gamma je Farbe im Farbausgleich (ältere Einstellungen
  lesen sich als 1,0). Abbrechen stellt die alten Werte wieder her. Ohne Messgerät ist das eine
  Einstellung nach Auge, keine Messung; ein Colorimeter wird nicht unterstützt.
- Debug-Builds mit `DISPLAY_ENGINE_VIRTUAL_ONLY` laufen jetzt neben dem normalen Programm
  (eigene Instanz-Sperre).

## Was ich selbst geprüft habe und was nicht

- **Geprüft:** Alles kompiliert ohne Clippy-Warnungen. Automatische Tests für die Liste
  (unsichere Pfade, doppelte Kennungen, falsche Prüfsummen fallen weg) und für SHA-256.
- **Im Fenster gesehen** (Release-Build, nur virtuelle Displays): Bibliothek und „Entdecken“
  in Hell, Einstellungen „Allgemein“ (Dunkel und Hell), „Audio“ und „Über“. „Entdecken“ erreicht
  GitHub und meldet erwartungsgemäß „Server antwortet mit 404“, weil die Sammlung fehlt.
- **Nicht geprüft:**
  - Die Sammlung ist noch leer. Herunterladen konnte ich deshalb nicht gegen echte Dateien
    prüfen.
  - Teilen habe ich nur gegen einen lokalen Testserver mit nachgebildetem GitHub geprüft:
    Hochladen aus dem Programm, Fehlermeldungen, Liste der eigenen Einreichungen, Dashboard,
    Freigeben (Commit-Inhalt), Ablehnen, Sperren. Nicht geprüft: echte GitHub-Anmeldung per
    Code, das Speichern in der Windows-Anmeldeinformationsverwaltung, der echte Server hinter
    HTTPS und ein echter Commit ins Repository.
  - Tonwiedergabe habe ich nicht gehört, und „Stumm, wenn eine andere Anwendung Ton abspielt“
    habe ich nicht mit einer anderen Anwendung geprüft.
  - „Media Foundation (Hardware)“ habe ich nicht mit einer Grafikkarte verglichen.
  - Randbild und Kalibrierung habe ich nur am virtuellen Display angesehen, nicht an deinem
    TURZX 9,2". Ob die feinen Linien des Gamma-Bilds auf dem echten Panel sauber ankommen
    (Videos gehen als JPEG hin, Standbilder nicht), ist ungeprüft.
