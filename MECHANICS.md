# PipeWire Panel: values used

| Value | Where it comes from |
|---|---|
| Buffer: smallest 32, largest 2048, normal 1024 samples | `pw-metadata -n settings 0` on PipeWire 1.0.5 |
| Normal sample rate 48000 Hz | `pw-metadata -n settings 0` on PipeWire 1.0.5 |
| Buffer choices: 32 to 8192, powers of two | the panel's choice (estimated) |
| Sample rate choices: 44100 to 192000 Hz | the panel's choice (estimated) |
| Device list refreshed every 3 s | the panel's choice (estimated) |
| Latency = samples / sample rate × 1000 ms | calculated by the panel |
| 0 in `clock.force-quantum` and `clock.force-rate` = automatic | PipeWire settings |
