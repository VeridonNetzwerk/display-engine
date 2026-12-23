# Feste Apps und Mauszeiger auf dem Display

**Ziel:** Ein Programm (z. B. Claude) liegt fest auf dem kleinen Display, startet mit dem PC und
lässt sich mit Maus und Tastatur bedienen. Windows kennt dafür keinen zusätzlichen Bildschirm,
es gibt dort also auch keine Taskleiste.

**Wege:** (a) virtueller Bildschirm mit Treiber, (b) Fenster am Bildschirmrand parken und
spiegeln. Gewählt: (b), weil Windows das Display nicht als Bildschirm sehen soll und kein
signierter Treiber nötig ist.

## Ablauf
- Eintrag „Programmfenster“ mit Schalter „Anheften“ (`pinned`), Startbefehl
  (`launch`) und Kante für den Mauszeiger (`edge`).
- `dock.rs`: Das Fenster bekommt die Größe des Displays und liegt in der Ecke unten rechts des
  Bildschirms, ein Pixel ragt herein, fast durchsichtig und für die Maus durchlässig. Ganz außerhalb halten
  Chromium-Programme (auch Electron) das Zeichnen an; das wurde ausprobiert.
- Alte Lage und Fensterstil stehen als Eigenschaften am Fenster selbst. So lässt es sich auch nach
  einem Absturz zurücklegen (beim Start und Beenden von Display Engine).
- `cursor.rs`: Drückt man die Maus über die gewählte Kante, geht sie aufs Display. Bewegung, Tasten
  und Rad gehen als Nachrichten ans Fenster, ein Klick gibt ihm den Tastaturfokus. Zurück geht es über dieselbe Kante.
- Sicherheit: Liefert die Bildquelle 3 s nichts mehr, wird die Maus freigegeben. In Spielen
  (Maus eingesperrt oder versteckt) wechselt sie nicht.

## Grenzen
- Auswahllisten und Rechtsklick-Menüs sind oft eigene Fenster und fehlen dann auf dem Display.
- Programme mit Mindestgröße werden verkleinert gezeigt.
