//! Values taken from the original Windows settings dialog (see MECHANICS.md).

/// Sample rates the original dialog offers, in order (RDDP1202.EXE data 0x140241258,
/// read by FUN_140007380). Each one is only shown when the device supports it.
pub const RATES: [u32; 7] = [44100, 48000, 88200, 96000, 176400, 192000, 352800];

/// Number of positions on the "Audio Buffer Size" slider (FUN_140004880 clamps 0..=9).
pub const BUFFER_POSITIONS: usize = 10;

/// Default slider position: the sixth from the left (index 5). Readme + FUN_140006890
/// places the "default" marker (control 0x425) under tick 5.
pub const DEFAULT_POSITION: usize = 5;

/// Buffer sizes in samples for each slider position, by sample-rate family
/// (RDDP1202.EXE data 0x1402411b8, four tables of ten).
const BUF_X1: [u32; 10] = [48, 48, 64, 96, 128, 256, 384, 512, 1024, 2048];
const BUF_X2: [u32; 10] = [96, 96, 128, 192, 256, 512, 768, 1024, 2048, 4096];
const BUF_X4: [u32; 10] = [192, 192, 256, 384, 512, 1024, 1536, 2048, 4096, 8192];
const BUF_X8: [u32; 10] = [384, 384, 512, 768, 1024, 2048, 3072, 4096, 8192, 16384];

pub fn buffer_table(rate: u32) -> &'static [u32; 10] {
    match rate {
        0..=50_000 => &BUF_X1,
        50_001..=100_000 => &BUF_X2,
        100_001..=200_000 => &BUF_X4,
        _ => &BUF_X8,
    }
}

pub fn buffer_samples(rate: u32, position: usize) -> u32 {
    buffer_table(rate)[position.min(BUFFER_POSITIONS - 1)]
}

/// One-way latency in milliseconds for a buffer at a rate.
pub fn latency_ms(samples: u32, rate: u32) -> f32 {
    if rate == 0 {
        return 0.0;
    }
    samples as f32 * 1000.0 / rate as f32
}

/// USB identity of the unit (RDIF1202.INF: USB\VID_0582&PID_0217).
pub const USB_VENDOR: &str = "0582";
pub const USB_PRODUCT: &str = "0217";

/// Device names from RDIF1202.INF. Audio pairs: MAIN, DRY, SUB. MIDI: two ports.
pub const AUDIO_PAIRS: [&str; 3] = ["MAIN", "DRY", "SUB"];
pub const MIDI_NAMES: [&str; 2] = ["GT-1000", "GT-1000 DAW CTRL"];
