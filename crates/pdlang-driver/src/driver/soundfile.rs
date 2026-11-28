//! The compile-time sound-file decoder of `--embed-file` / `-fembed-files` (docs/DESIGN-soundfiler.md section 6):
//! WAVE (PCM 16 / 24 bit, IEEE float 32, and `WAVE_FORMAT_EXTENSIBLE` around them) and AIFF / AIFF-C (16 / 24 bit,
//! `NONE`, `sowt`, `fl32`), each read as Pd 0.56-5 reads it (`src/d_soundfile_wave.c` `wave_readheader`,
//! `src/d_soundfile_aiff.c` `aiff_readheader`), with Pd's sample arithmetic (`soundfile_xferin_words`,
//! `src/d_soundfile.c:539-640`, B11), so every float is the one Pd's table holds.
//!
//! A header Pd cannot read gives Pd's `soundfile_strerror` text; a file Pd reads that pdlang does not embed yet (CAF,
//! NeXT, 8-bit, 64-bit float) is named for the compile's refusal.

use pdlang_control::control::soundfiler::{DecodeError, Decoded};

/// `SCALE` (`src/d_soundfile.c:42`): 2^-31.
const SCALE: f64 = 1.0 / (1024.0 * 1024.0 * 1024.0 * 2.0);

const WAVE_FORMAT_PCM: u16 = 1;
const WAVE_FORMAT_FLOAT: u16 = 3;
const WAVE_FORMAT_EXT: u16 = 0xfffe;

const UNKNOWN: DecodeError = DecodeError::Header("unknown header format");
const MALFORMED: DecodeError = DecodeError::Header("bad header format");
const SAMPLEFMT: DecodeError = DecodeError::Header("unsupported sample format");

fn u16le(b: &[u8], at: usize) -> Option<u16> {
    b.get(at..at + 2).map(|s| u16::from_le_bytes([s[0], s[1]]))
}
fn u32le(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}
fn u16be(b: &[u8], at: usize) -> Option<u16> {
    b.get(at..at + 2).map(|s| u16::from_be_bytes([s[0], s[1]]))
}
fn u32be(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 4)
        .map(|s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}

/// The sample format of a file's data.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Format {
    channels: u32,
    bytes_per_sample: u32,
    float: bool,
    big_endian: bool,
    sample_rate: u32,
    /// The byte offset of the first sample.
    header_size: usize,
    /// The data bytes the header promises.
    byte_limit: u64,
}

/// Decode `bytes`, skipping `skip` frames (`-skip`).
pub(crate) fn decode(bytes: &[u8], skip: u64) -> Result<Decoded, DecodeError> {
    let fmt = header(bytes)?;
    let bpf = (fmt.channels * fmt.bytes_per_sample) as u64;
    // `open_soundfile_via_canvas(.., skipframes)` (src/d_soundfile.c:427-437): the header's limit less the skip.
    let skip_bytes = skip.saturating_mul(bpf);
    let limit = fmt.byte_limit.saturating_sub(skip_bytes);
    let frames = limit / bpf;
    let start = (fmt.header_size as u64).saturating_add(skip_bytes);
    let avail = (bytes.len() as u64).saturating_sub(start) / bpf;
    let held = avail.min(frames) as usize;
    let mut data = vec![Vec::with_capacity(held); fmt.channels as usize];
    let bps = fmt.bytes_per_sample as usize;
    for f in 0..held {
        for (c, ch) in data.iter_mut().enumerate() {
            let at = start as usize + f * bpf as usize + c * bps;
            let s = &bytes[at..at + bps];
            ch.push(sample(s, fmt));
        }
    }
    Ok(Decoded {
        sample_rate: fmt.sample_rate,
        header_size: fmt.header_size as u32,
        channels: fmt.channels,
        bytes_per_sample: fmt.bytes_per_sample,
        big_endian: fmt.big_endian,
        frames,
        data,
    })
}

/// One sample as `soundfile_xferin_words` converts it: 16 and 24 bit through `SCALE * (int << 16 / << 8)`, 32 bit as
/// the IEEE float it is.
fn sample(s: &[u8], fmt: Format) -> f32 {
    let be = fmt.big_endian;
    match (fmt.bytes_per_sample, fmt.float) {
        (2, false) => {
            let (hi, lo) = if be { (s[0], s[1]) } else { (s[1], s[0]) };
            let v = ((hi as u32) << 24 | (lo as u32) << 16) as i32;
            (SCALE * v as f64) as f32
        }
        (3, false) => {
            let (hi, mid, lo) = if be {
                (s[0], s[1], s[2])
            } else {
                (s[2], s[1], s[0])
            };
            let v = ((hi as u32) << 24 | (mid as u32) << 16 | (lo as u32) << 8) as i32;
            (SCALE * v as f64) as f32
        }
        _ => {
            let w = [s[0], s[1], s[2], s[3]];
            f32::from_bits(if be {
                u32::from_be_bytes(w)
            } else {
                u32::from_le_bytes(w)
            })
        }
    }
}

/// The header of a WAVE or AIFF / AIFF-C file (Pd's type is found from the first bytes, `soundfile_findtype`).
fn header(b: &[u8]) -> Result<Format, DecodeError> {
    match b.get(0..4) {
        Some(b"RIFF") if b.get(8..12) == Some(b"WAVE") => wave(b),
        Some(b"RF64") => Err(DecodeError::Unsupported("an RF64 file".into())),
        Some(b"FORM") => aiff(b),
        Some(b"caff") => Err(DecodeError::Unsupported("a CAF file".into())),
        Some(b".snd") | Some(b"dns.") => Err(DecodeError::Unsupported("a NeXT file".into())),
        _ => Err(UNKNOWN),
    }
}

fn wave(b: &[u8]) -> Result<Format, DecodeError> {
    let mut at = 12usize;
    let mut fmt: Option<(u32, u32, u32, bool)> = None;
    loop {
        let id = b.get(at..at + 4).ok_or(UNKNOWN)?;
        let size = u32le(b, at + 4).ok_or(UNKNOWN)?;
        if id == b"fmt " {
            let c = at + 8;
            let tag = u16le(b, c).ok_or(UNKNOWN)?;
            let channels = u16le(b, c + 2).ok_or(UNKNOWN)? as u32;
            let sr = u32le(b, c + 4).ok_or(UNKNOWN)?;
            let bits = u16le(b, c + 14).ok_or(UNKNOWN)?;
            let tag = match tag {
                WAVE_FORMAT_EXT if size == 16 => return Err(SAMPLEFMT),
                WAVE_FORMAT_EXT => u16le(b, c + 24).ok_or(UNKNOWN)?,
                t => t,
            };
            if tag != WAVE_FORMAT_PCM && tag != WAVE_FORMAT_FLOAT {
                return Err(SAMPLEFMT);
            }
            let float = tag == WAVE_FORMAT_FLOAT;
            let bps = (bits / 8) as u32;
            match (bps, float) {
                (2 | 3, _) | (4, true) => {}
                (8, true) => return Err(DecodeError::Unsupported("a 64-bit float file".into())),
                (1, _) => return Err(DecodeError::Unsupported("an 8-bit file".into())),
                _ => return Err(SAMPLEFMT),
            }
            if channels == 0 {
                return Err(MALFORMED);
            }
            fmt = Some((channels, bps, sr, float));
        } else if id == b"data" {
            let (channels, bytes_per_sample, sample_rate, float) = fmt.ok_or(MALFORMED)?;
            let mut byte_limit = size as u64;
            if byte_limit & 1 == 1 {
                byte_limit += 1;
            }
            return Ok(Format {
                channels,
                bytes_per_sample,
                float,
                big_endian: false,
                sample_rate,
                header_size: at + 8,
                byte_limit,
            });
        }
        let mut next = at + 8 + size as usize;
        if next & 1 == 1 {
            next += 1;
        }
        at = next;
    }
}

/// `aiff_getsamplerate` (`src/d_soundfile_aiff.c:170-187`): the 80-bit extended rate, rounded as Pd rounds it.
fn aiff_rate(s: &[u8]) -> u32 {
    let mut mantissa = u32::from_be_bytes([s[2], s[3], s[4], s[5]]);
    let mut exponent = 30u8.wrapping_sub(s[1]);
    let mut last = 0u32;
    while exponent > 0 {
        exponent -= 1;
        last = mantissa;
        mantissa >>= 1;
    }
    if last & 1 == 1 {
        mantissa += 1;
    }
    mantissa
}

fn aiff(b: &[u8]) -> Result<Format, DecodeError> {
    let aifc = match b.get(8..12) {
        Some(b"AIFF") => false,
        Some(b"AIFC") => true,
        _ => return Err(UNKNOWN),
    };
    let mut at = 12usize;
    let mut comm: Option<(u32, u32, u32, bool, bool)> = None;
    loop {
        let id = b.get(at..at + 4).ok_or(UNKNOWN)?;
        let size = u32be(b, at + 4).ok_or(UNKNOWN)?;
        let c = at + 8;
        if id == b"COMM" {
            let channels = u16be(b, c).ok_or(UNKNOWN)? as u32;
            let bits = u16be(b, c + 6).ok_or(UNKNOWN)?;
            let rate = b.get(c + 8..c + 18).ok_or(UNKNOWN)?;
            let bps = match bits {
                16 => 2,
                24 => 3,
                32 => 4,
                64 => 8,
                8 => return Err(DecodeError::Unsupported("an 8-bit file".into())),
                _ => return Err(SAMPLEFMT),
            };
            let (mut big, mut float) = (true, false);
            if aifc {
                match b.get(c + 18..c + 22).ok_or(UNKNOWN)? {
                    b"NONE" => {}
                    b"sowt" => big = false,
                    b"fl32" | b"FL32" | b"fl64" => {
                        if bps != 4 && bps != 8 {
                            return Err(MALFORMED);
                        }
                        float = true;
                    }
                    _ => return Err(SAMPLEFMT),
                }
            }
            if (bps == 4 || bps == 8) && !float {
                return Err(SAMPLEFMT);
            }
            if bps == 8 {
                return Err(DecodeError::Unsupported("a 64-bit float file".into()));
            }
            if channels == 0 {
                return Err(MALFORMED);
            }
            comm = Some((channels, bps, aiff_rate(rate), big, float));
        } else if id == b"SSND" {
            let (channels, bytes_per_sample, sample_rate, big_endian, float) =
                comm.ok_or(MALFORMED)?;
            // The data chunk's offset and block size (8 bytes) come before the samples.
            return Ok(Format {
                channels,
                bytes_per_sample,
                float,
                big_endian,
                sample_rate,
                header_size: at + 16,
                byte_limit: (size as u64).saturating_sub(8),
            });
        } else if id == b"CSND" {
            return Err(SAMPLEFMT);
        }
        let mut next = at + 8 + size as usize;
        if next & 1 == 1 {
            next += 1;
        }
        at = next;
    }
}

#[cfg(test)]
mod tests {
    //! The decoder on the probes' own files, `harness/testdata/soundfiler-cycle293/gen_sounds.py`'s, made here by
    //! the same formulas: every value is the one libpd 0.56-5 printed for the probe (the loop's
    //! `.10km/evidence/cycle293-worker3-lklr70jq/probes-libpd/<row>.txt`), compared as bits.
    use super::*;

    fn wav(nch: u16, bits: u16, sr: u32, data: &[u8], fmt: u16, promise: Option<u32>) -> Vec<u8> {
        let size = promise.unwrap_or(data.len() as u32);
        let bpf = nch * bits / 8;
        let mut v = b"RIFF".to_vec();
        v.extend((36 + size).to_le_bytes());
        v.extend(b"WAVEfmt ");
        v.extend(16u32.to_le_bytes());
        v.extend(fmt.to_le_bytes());
        v.extend(nch.to_le_bytes());
        v.extend(sr.to_le_bytes());
        v.extend((sr * bpf as u32).to_le_bytes());
        v.extend(bpf.to_le_bytes());
        v.extend(bits.to_le_bytes());
        v.extend(b"data");
        v.extend(size.to_le_bytes());
        v.extend(data);
        v
    }

    fn m16() -> Vec<u8> {
        (0..1000i32)
            .flat_map(|i| (((i % 200 - 100) * 256) as i16).to_le_bytes())
            .collect()
    }

    /// AIFF, 1 channel, 24 bit, 22050 Hz, 300 frames of `(i - 150) * 4096` (gen_sounds.py's `m24.aiff`).
    fn m24() -> Vec<u8> {
        let data: Vec<u8> = (0..300i32)
            .flat_map(|i| {
                let b = ((i - 150) * 4096 * 256).to_be_bytes();
                [b[0], b[1], b[2]]
            })
            .collect();
        let mut comm = 1i16.to_be_bytes().to_vec();
        comm.extend(300u32.to_be_bytes());
        comm.extend(24i16.to_be_bytes());
        let e = 31 - 22050u32.leading_zeros();
        comm.extend(((16383 + e) as u16).to_be_bytes());
        comm.extend(((22050u64) << (63 - e)).to_be_bytes());
        let mut ssnd = vec![0u8; 8];
        ssnd.extend(&data);
        let mut body = b"AIFFCOMM".to_vec();
        body.extend((comm.len() as u32).to_be_bytes());
        body.extend(&comm);
        body.extend(b"SSND");
        body.extend((ssnd.len() as u32).to_be_bytes());
        body.extend(&ssnd);
        let mut v = b"FORM".to_vec();
        v.extend((body.len() as u32).to_be_bytes());
        v.extend(body);
        v
    }

    /// The float of Pd's `%g` text `t` (the probe's printed value).
    fn g(t: &str) -> u32 {
        t.parse::<f32>().unwrap().to_bits()
    }

    fn bits(v: &[f32]) -> Vec<u32> {
        v.iter().map(|x| x.to_bits()).collect()
    }

    /// `psf_resize_up`: `info: 44100 44 1 2 l`, `get-t-0: -0.78125 -0.773438 -0.765625`, `get-t-997: 0.757812
    /// 0.765625 0.773438` (each 16-bit value / 32768 is exact, so `%g`'s six digits name one float).
    #[test]
    fn m16_wave_is_pds_floats() {
        let d = decode(&wav(1, 16, 44100, &m16(), 1, None), 0).unwrap();
        assert_eq!(
            (
                d.sample_rate,
                d.header_size,
                d.channels,
                d.bytes_per_sample,
                d.big_endian
            ),
            (44100, 44, 1, 2, false)
        );
        assert_eq!(d.frames, 1000);
        let t = &d.data[0];
        assert_eq!(
            bits(&t[0..3]),
            vec![g("-0.78125"), (-0.7734375f32).to_bits(), g("-0.765625")]
        );
        assert_eq!(bits(&t[997..1000]), bits(&[0.7578125, 0.765625, 0.7734375]));
        assert_eq!(format!("{}", t[1]), "-0.7734375");
        for (i, v) in t.iter().enumerate() {
            assert_eq!(
                v.to_bits(),
                (((i as i32 % 200) - 100) as f32 * 256.0 / 32768.0).to_bits()
            );
        }
    }

    /// `psf_skip` (`-skip 100`): `frames: 900`, `get-t-0: 0 0.0078125`.
    #[test]
    fn skip_starts_at_the_frame() {
        let d = decode(&wav(1, 16, 44100, &m16(), 1, None), 100).unwrap();
        assert_eq!(d.frames, 900);
        assert_eq!(bits(&d.data[0][0..2]), vec![g("0"), g("0.0078125")]);
    }

    /// `psf_stereo2`: `info: 48000 44 2 2 l`, `get-a-1: 0.000976562 0.00195312`, `get-b-1: -0.000976562 -0.00195312`,
    /// `get-b-599: -0.584961` (left `i * 32`, right `-i * 32`, / 32768).
    #[test]
    fn stereo_channels_split() {
        let data: Vec<u8> = (0..600i16)
            .flat_map(|i| {
                let mut f = (i * 32).to_le_bytes().to_vec();
                f.extend((-i * 32).to_le_bytes());
                f
            })
            .collect();
        let d = decode(&wav(2, 16, 48000, &data, 1, None), 0).unwrap();
        assert_eq!((d.sample_rate, d.channels, d.frames), (48000, 2, 600));
        assert_eq!(
            bits(&d.data[0][1..3]),
            bits(&[32.0 / 32768.0, 64.0 / 32768.0])
        );
        assert_eq!(format!("{:.6}", d.data[0][1]), "0.000977");
        assert_eq!(
            d.data[1][599].to_bits(),
            (-599.0f32 * 32.0 / 32768.0).to_bits()
        );
    }

    /// The files above are the ones `gen_sounds.py` writes, byte for byte (the script is run into a temp folder),
    /// and the script's other files decode as the probes print them.
    #[test]
    fn gen_sounds_files_are_the_tests_files() {
        let root = env!("CARGO_MANIFEST_DIR");
        let script = format!(
            "{}/../../harness/testdata/soundfiler-cycle293/gen_sounds.py",
            root
        );
        let dir = std::env::temp_dir().join(format!("pdlang_sf_{}", std::process::id()));
        let st = std::process::Command::new("python3")
            .arg(&script)
            .arg(&dir)
            .output()
            .expect("python3 runs");
        assert!(
            st.status.success(),
            "{}",
            String::from_utf8_lossy(&st.stderr)
        );
        let read = |f: &str| std::fs::read(dir.join(f)).expect("written");
        assert_eq!(read("m16.wav"), wav(1, 16, 44100, &m16(), 1, None));
        assert_eq!(read("m24.aiff"), m24());
        assert_eq!(
            read("short.wav"),
            wav(1, 16, 44100, &m16()[..800], 1, Some(2000))
        );
        assert_eq!(read("empty.wav"), wav(1, 16, 44100, &[], 1, None));
        assert_eq!(decode(&read("bad.wav"), 0), Err(UNKNOWN));
        let s16 = decode(&read("s16.wav"), 0).unwrap();
        assert_eq!(s16.data[1][1].to_bits(), (-32.0f32 / 32768.0).to_bits());
        let f32w = decode(&read("f32.wav"), 0).unwrap();
        assert_eq!(f32w.data[0][1].to_bits(), g("0.0078125"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `psf_aiff24`: `info: 22050 54 1 3 b`, `get-t-0: -0.0732422 -0.0727539`, `get-t-150: 0 0.000488281`.
    #[test]
    fn aiff_24_bit_is_pds_floats() {
        let d = decode(&m24(), 0).unwrap();
        assert_eq!(
            (
                d.sample_rate,
                d.header_size,
                d.channels,
                d.bytes_per_sample,
                d.big_endian,
                d.frames
            ),
            (22050, 54, 1, 3, true, 300)
        );
        let t = &d.data[0];
        assert_eq!(t[0].to_bits(), (-150.0f32 * 4096.0 / 8388608.0).to_bits());
        assert_eq!(format!("{:.7}", t[0]), "-0.0732422");
        assert_eq!(bits(&t[150..152]), bits(&[0.0, 4096.0 / 8388608.0]));
    }

    /// `psf_float`: `info: 32000 44 1 4 l`, `get-t-1: 0.0078125 0.015625`, `get-t-99: 0.773438` (`i / 128`).
    #[test]
    fn float_wave_is_the_ieee_float() {
        let data: Vec<u8> = (0..100)
            .flat_map(|i| (i as f32 / 128.0).to_le_bytes())
            .collect();
        let d = decode(&wav(1, 32, 32000, &data, 3, None), 0).unwrap();
        assert_eq!(
            (d.sample_rate, d.bytes_per_sample, d.frames),
            (32000, 4, 100)
        );
        assert_eq!(bits(&d.data[0][1..3]), vec![g("0.0078125"), g("0.015625")]);
        assert_eq!(d.data[0][99].to_bits(), (99.0f32 / 128.0).to_bits());
    }

    /// `psf_short`: the header promises 1000 frames, the file holds 400 (B12); `psf_empty`: 0 frames.
    #[test]
    fn short_and_empty_files() {
        let short: Vec<u8> = m16()[..800].to_vec();
        let d = decode(&wav(1, 16, 44100, &short, 1, Some(2000)), 0).unwrap();
        assert_eq!((d.frames, d.data[0].len()), (1000, 400));
        assert_eq!(d.data[0][399].to_bits(), g("0.7734375"));
        let d = decode(&wav(1, 16, 44100, &[], 1, None), 0).unwrap();
        assert_eq!((d.frames, d.data[0].len(), d.header_size), (0, 0, 44));
    }

    /// `psf_badheader`: Pd's `unknown header format`; the files pdlang does not embed are named.
    #[test]
    fn bad_and_unsupported_files() {
        assert_eq!(decode(b"this is no wave\n", 0), Err(UNKNOWN));
        let eight = wav(1, 8, 44100, &[0u8; 10], 1, None);
        assert!(
            matches!(decode(&eight, 0), Err(DecodeError::Unsupported(w)) if w.contains("8-bit"))
        );
        let f64w = wav(1, 64, 44100, &[0u8; 16], 3, None);
        assert!(
            matches!(decode(&f64w, 0), Err(DecodeError::Unsupported(w)) if w.contains("64-bit"))
        );
        assert!(
            matches!(decode(b"caff\0\x01\0\0", 0), Err(DecodeError::Unsupported(w)) if w.contains("CAF"))
        );
        assert!(
            matches!(decode(b".snd\0\0\0\x18", 0), Err(DecodeError::Unsupported(w)) if w.contains("NeXT"))
        );
    }

    /// The reference host's decoder (examples/host-c/pdlang_soundfile.c, `pdlang_sf_decode` of a `-resize` read)
    /// gives the same info list, frame count and floats as this one, on 16-bit WAVE (with `-skip`), 24-bit AIFF,
    /// float WAVE and a truncated file. Compiled with the C compiler `cc`; skipped (with a note) where there is none.
    #[test]
    fn the_reference_host_decodes_as_this_decoder() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dir = std::env::temp_dir().join(format!("pdlang_sfdec_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let main = dir.join("main.c");
        std::fs::write(
            &main,
            r#"#include <stdio.h>
#include <stdlib.h>
#include "pdlang.h"
int32_t pdlang_sf_decode(const uint8_t *, size_t, const char *, const char *, uint32_t, uint32_t, int32_t,
                         pdlang_table_buf *, pdlang_load_result *, float *(*)(void *, uint32_t),
                         void (*)(void *, const char *), void *);
static float *al(void *u, uint32_t n) { (void)u; return (float *)malloc((n ? n : 1) * sizeof(float)); }
void pdlang_host_print_str(void *c, uint32_t t, const char *s) { (void)c; (void)t; (void)s; }
int main(int argc, char **argv) {
  static uint8_t b[1 << 20];
  FILE *f = fopen(argv[1], "rb");
  size_t n = fread(b, 1, sizeof b, f);
  pdlang_table_buf t = {NULL, 0};
  pdlang_load_result r;
  int rc = pdlang_sf_decode(b, n, NULL, "x", (uint32_t)atoi(argv[2]), UINT32_MAX, 1, &t, &r, al, NULL, NULL);
  printf("%d %u %g %d %d %d %d\n", rc, r.frames, r.sample_rate, r.header_size, r.channels, r.bytes_per_sample,
         r.big_endian);
  for (uint32_t i = 0; i < t.capacity; ++i) printf("%08x\n", *(uint32_t *)&t.data[i]);
  return 0;
}
"#,
        )
        .unwrap();
        let exe = dir.join("dec");
        let cc = std::process::Command::new("cc")
            .arg("-O2")
            .arg("-I")
            .arg(root.join("include"))
            .arg("-o")
            .arg(&exe)
            .arg(&main)
            .arg(root.join("examples/host-c/pdlang_soundfile.c"))
            .output();
        let Ok(cc) = cc else {
            eprintln!("note: no `cc`: the reference host's decoder is not compared");
            return;
        };
        assert!(
            cc.status.success(),
            "{}",
            String::from_utf8_lossy(&cc.stderr)
        );
        let f32w: Vec<u8> = (0..50i32)
            .flat_map(|i| (i as f32 / 128.0).to_le_bytes())
            .collect();
        let short: Vec<u8> = m16()[..800].to_vec();
        let files = [
            (wav(1, 16, 44100, &m16(), 1, None), 0u64),
            (wav(1, 16, 44100, &m16(), 1, None), 100),
            (m24(), 0),
            (wav(1, 32, 32000, &f32w, 3, None), 0),
            (wav(1, 16, 44100, &short, 1, Some(2000)), 0),
        ];
        for (k, (bytes, skip)) in files.iter().enumerate() {
            let p = dir.join(format!("f{}.snd", k));
            std::fs::write(&p, bytes).unwrap();
            let out = std::process::Command::new(&exe)
                .arg(&p)
                .arg(skip.to_string())
                .output()
                .unwrap();
            let text = String::from_utf8(out.stdout).unwrap();
            let mut lines = text.lines();
            let d = decode(bytes, *skip).unwrap();
            let held = d.data[0].len() as u64;
            assert_eq!(
                lines.next().unwrap(),
                format!(
                    "0 {} {} {} {} {} {}",
                    d.frames.min(held),
                    d.sample_rate,
                    d.header_size,
                    d.channels,
                    d.bytes_per_sample,
                    d.big_endian as i32
                ),
                "file {}",
                k
            );
            let mut want: Vec<String> = d.data[0]
                .iter()
                .map(|v| format!("{:08x}", v.to_bits()))
                .collect();
            want.resize(d.frames as usize, "00000000".into());
            let got: Vec<&str> = lines.collect();
            assert_eq!(got, want, "file {}", k);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
