# Phase 2 – Oberfläche: Implementierungsplan

**Ziel:** Slint-Fenster nach Mockup mit Tray, Bibliothek, Vorschau, Display-Auswahl, DE/EN,
Leer- und Fehlerzuständen. Ein Bild ist in höchstens 3 Klicks auf dem Display.

**Spec:** docs/design/2026-11-28-display-engine-design.md (Abschnitte 3, 4, 5)

## Aufteilung

| Crate | Neu/Änderung |
|---|---|
| `de-core` (neu) | `paths` (Einstellungsordner, `DISPLAY_ENGINE_CONFIG_DIR` für Tests), `settings` (Sprache, In-Tray-schließen, je Display Drehung/Helligkeit), `library` (Einträge mit Pfad und Platzierung), `consent` (aus der CLI verschoben). TOML, atomar geschrieben. |
| `de-devices` | `procs::vendor_apps_running()` (aus der CLI verschoben) |
| `de-render` | `preview::preview_image()` (aus `window.rs` verschoben) |
| `display-engine` | Binärdatei heißt jetzt `de` (Kommandozeile, ohne Admin) |
| `de-ui` (neu) | Binärdatei `display-engine` (Fenster + Tray). Admin-Manifest nur im Release-Build; `DE_AS_INVOKER=1` beim Bauen schaltet es für Messungen ab. |

## Engine (`de-ui/src/engine.rs`)

Eigener Thread, besitzt alle Displays. Generisch über `trait Backend { fn scan(); fn open(key) }`,
damit Tests mit virtuellen Displays laufen.

- Befehle: `Show { key, frame }`, `Brightness { key, value }`, `Rescan`, `Grant { key }`, `Quit`.
- Ereignisse an die UI: `Devices(Vec<DeviceState>)`, `Shown { key }`, `Failed { key, message, detail }`.
- Alle 2 s Scan. Verschwundenes Gerät → Verbindung weg. Wiederkehrendes Gerät mit letztem Bild →
  neu verbinden und Bild + Helligkeit erneut senden.
- Verbinden erst beim ersten Senden. Ungeprüfte Modelle ohne Zustimmung → `Failed` mit Hinweis.
- Virtuelles Display `virtual:<modell>` ist immer in der Liste.

Tests: Show auf virtuell; Gerät verschwindet und kommt wieder → Bild erneut gesendet;
ungeprüft ohne Zustimmung → nichts geöffnet; Zustimmung → gesendet.

## Übersetzungen

`de-ui/lang/de.json`, `en.json` (Schlüssel → Text). In Slint: `T.tr("schluessel", T.rev)`.
Test: beide Dateien haben dieselben Schlüssel; jeder Schlüssel aus den `.slint`-Dateien und aus
`t("…")` im Rust-Code existiert.

## Fenster

Reiter Bibliothek / Editor (Phase 4) / Konverter (Phase 5) / Geräte; Display-Auswahl oben rechts;
Zahnrad = Einstellungen. Bibliothek: Filter links (Suche, Ausrichtung, nur passende), Kacheln im
Seitenverhältnis des Displays, rechts echte Vorschau + Karten (Einpassen, Zoom, Versatz, Drehung des
Displays, Helligkeit) + „Anzeigen“. Doppelklick auf Kachel sendet sofort. Leerzustände: keine
Bilder; kein Display (3 Prüfschritte + „Virtuelles Display verwenden“); Hersteller-App läuft.
Fehler: Klartext + aufklappbare Details.

Schließen → Fenster wird freigegeben, Tray bleibt. Tray: Öffnen, Helligkeit je Display, Beenden.

## Abschluss

Screenshots, Messung (Tray allein, Fenster offen), `docs/phases/phase-2.md` mit Testschritten.
