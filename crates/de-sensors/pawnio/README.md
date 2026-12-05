# PawnIO-Module

Diese drei Dateien stammen unverändert aus dem offiziellen Release der PawnIO-Module:

- Quelle: <https://github.com/namazso/PawnIO.Modules>, Release 0.2.12 (`release_0_2_12.zip`,
  SHA-256 `09698897ce19b92f1043a2e322cfcf0b1fe823e0b576971b178a65244fb0af9d`)
- `AMDFamily17.bin`: liest MSR (nur eine feste Liste) und SMN bei AMD Zen (Familie 17h–1Ah)
- `IntelMSR.bin`: liest MSR (nur eine feste Liste) bei Intel
- `LpcIO.bin`: Zugriff auf den Super-I/O-Chip des Mainboards (nur dessen Ports und die
  Ports seines Hardware-Monitors). Display Engine liest damit nur Lüfterdrehzahlen beim
  Nuvoton NCT6798D; geschrieben werden nur Auswahl- und Adressbytes, keine Einstellungen.
- Lizenz: LGPL-2.1, siehe `COPYING`. Die Quelltexte (`AMDFamily17.p`, `IntelMSR.p`, `LpcIO.p`) liegen im
  oben genannten Repository.

Die Module sind vom PawnIO-Autor signiert. Der PawnIO-Treiber lädt nur signierte Module.
Display Engine bettet sie ein. Bei `AMDFamily17` und `IntelMSR` ruft es nur Lesefunktionen auf
(`ioctl_read_msr`, `ioctl_read_smn`), bei `LpcIO` die Portzugriffe für das Auslesen. Den Treiber selbst liefert Display Engine nicht mit; er kommt von
<https://pawnio.eu>.
