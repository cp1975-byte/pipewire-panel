# GT-1000 driver settings — values from the original

Original: GT-1000 Driver 1.1.1 for Windows (RDDP1202.EXE = "Driver Settings" dialog,
RDWM1202.SYS = kernel driver, RDIF1202.INF = install file). Read with Ghidra.

The kernel driver itself is not rebuilt: on Linux the in-kernel `snd-usb-audio`
driver already handles the unit (observed on this machine: card 2 "GT1000",
6 ch FLOAT_LE 32-bit, 96000 Hz, playback + capture, 2 MIDI ports).
What is rebuilt is the settings dialog.

## Device identity
| Value | Source |
|---|---|
| USB VID 0x0582, PID 0x0217 | RDIF1202.INF `USB\VID_0582&PID_0217` |
| Audio devices, in order: MAIN, DRY, SUB | INF `WDM.Wv1..Wv3.szPname` |
| MIDI ports: "GT-1000", "GT-1000 DAW CTRL" | INF `WDM.Md1/Md2.szPname` |
| MAIN = USB ch 1–2, DRY = 3–4, SUB = 5–6 | **estimated** (order of Wv1..Wv3; channel pin map not read) |
| MIDI 1 = "GT-1000", MIDI 2 = "DAW CTRL" | **estimated** (same order as INF) |

## Sample rate (FUN_140007380)
- Candidate list at data 0x140241258: 44100, 48000, 88200, 96000, 176400, 192000, 352800.
- For each, the dialog asks the driver (DeviceIoControl 0x22232c) whether it is
  supported and only adds supported ones to the combo box, formatted `"%6d Hz"`.
- Linux version: same list, filtered by the rates ALSA reports for the unit.
- "Match with the ASIO sample rate" check box → Linux: "put the system at the
  GT-1000's rate" = PipeWire `clock.force-rate` (0 = automatic).

## Audio buffer size (FUN_140004880, FUN_140006890)
- Slider position read from trackbar (TBM_GETPOS 0x400), clamped to 0..9 → 10 positions.
- Default marker (control 0x425) placed under tick 5 → default = 6th from left
  (also stated in the readme).
- Samples per position by rate family (data 0x1402411b8, 4 × 10 ints):
  - ≤ 48 kHz: 48, 48, 64, 96, 128, 256, 384, 512, 1024, 2048
  - 88.2/96 kHz: 96, 96, 128, 192, 256, 512, 768, 1024, 2048, 4096
  - 176.4/192 kHz: 192, 192, 256, 384, 512, 1024, 1536, 2048, 4096, 8192
  - 352.8/384 kHz: 384, 384, 512, 768, 1024, 2048, 3072, 4096, 8192, 16384
- Label format `"%5d samples (%6d Hz)"` (string table in .rsrc, 0x1402c301c).
- Whether the driver overrides these at run time (IOCTL 0x2221e8 fills a table at
  0x140241000) is not settled; the static table is used.
- Linux version: applied as PipeWire `clock.force-quantum`; table picked by the
  system rate; latency shown = samples / rate × 1000 ms (own addition).

## Not carried over
- ASIO buffer size (ASIO does not exist on Linux; JACK/PipeWire use the same quantum).
- Driver install/uninstall (not needed on Linux).
