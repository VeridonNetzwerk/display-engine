# PawnIO Modules

These three files come unchanged from the official release of the PawnIO modules:

- Source: <https://github.com/namazso/PawnIO.Modules>, release 0.2.12 (`release_0_2_12.zip`,
  SHA-256 `09698897ce19b92f1043a2e322cfcf0b1fe823e0b576971b178a65244fb0af9d`)
- `AMDFamily17.bin`: reads MSR (only a fixed list) and SMN on AMD Zen (family 17h–1Ah)
- `IntelMSR.bin`: reads MSR (only a fixed list) on Intel
- `LpcIO.bin`: access to the motherboard's Super I/O chip (only its ports and the
  ports of its hardware monitor). Display Engine uses it only to read fan speeds on
  Nuvoton NCT6798D; only selection and address bytes are written, no settings.
- License: LGPL-2.1, see `COPYING`. The source files (`AMDFamily17.p`, `IntelMSR.p`, `LpcIO.p`) are located in the
  repository mentioned above.

The modules are signed by the PawnIO author. The PawnIO driver loads only signed modules.
Display Engine embeds them. With `AMDFamily17` and `IntelMSR` it only calls read functions
(`ioctl_read_msr`, `ioctl_read_smn`), with `LpcIO` the port accesses for reading. Display Engine does not supply the driver itself; it comes from
<https://pawnio.eu>.
