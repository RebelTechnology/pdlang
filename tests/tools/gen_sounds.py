#!/usr/bin/env python3
"""Write the probes' sound files from code into DIR (default: ./snd). No recorded sound is committed.

  python3 gen_sounds.py DIR

Every file is deterministic, so a probe's printed values can be checked by hand:

  m16.wav    WAVE PCM, 1 channel, 16 bit, 44100 Hz, 1000 frames; frame i = (i % 200 - 100) * 256
             (Pd's value = that / 32768: frame 0 = -0.78125, frame 100 = 0, frame 999 = 0.765625)
  s16.wav    WAVE PCM, 2 channels, 16 bit, 48000 Hz, 600 frames; left i * 32, right -i * 32
  m24.aiff   AIFF, 1 channel, 24 bit, 22050 Hz, 300 frames; frame i = (i - 150) * 4096
             (Pd's value = that / 2^23: frame 0 = -0.0732422)
  f32.wav    WAVE IEEE float (format 3), 1 channel, 32 bit, 32000 Hz, 100 frames; frame i = i / 128
  short.wav  m16.wav's header (1000 frames promised) with only its first 400 frames of data
  empty.wav  WAVE PCM, 1 channel, 16 bit, 44100 Hz, 0 frames
  bad.wav    16 bytes that are not a sound file header
"""
import struct
import sys
from pathlib import Path


def wav(nch, bits, sr, frames, fmt=1, promise=None):
    """A canonical 44-byte-header WAVE file (fmt 16 bytes, then data); `promise` overrides the data size field."""
    data = b"".join(frames)
    size = len(data) if promise is None else promise
    bpf = nch * bits // 8
    fmt_chunk = struct.pack("<HHIIHH", fmt, nch, sr, sr * bpf, bpf, bits)
    return (b"RIFF" + struct.pack("<I", 36 + size) + b"WAVE" + b"fmt " + struct.pack("<I", 16) + fmt_chunk
            + b"data" + struct.pack("<I", size) + data)


def ext80(x):
    """An IEEE 754 80-bit extended float (AIFF's COMM sample rate) of a positive integer."""
    e = x.bit_length() - 1
    return struct.pack(">HQ", 16383 + e, x << (63 - e))


def aiff(nch, bits, sr, frames):
    data = b"".join(frames)
    nframes = len(data) // (nch * bits // 8)
    comm = struct.pack(">hIh", nch, nframes, bits) + ext80(sr)
    ssnd = struct.pack(">II", 0, 0) + data
    body = b"AIFF" + b"COMM" + struct.pack(">I", len(comm)) + comm + b"SSND" + struct.pack(">I", len(ssnd)) + ssnd
    return b"FORM" + struct.pack(">I", len(body)) + body


def main():
    out = Path(sys.argv[1] if len(sys.argv) > 1 else "snd")
    out.mkdir(parents=True, exist_ok=True)
    m16 = [struct.pack("<h", (i % 200 - 100) * 256) for i in range(1000)]
    files = {
        "m16.wav": wav(1, 16, 44100, m16),
        "s16.wav": wav(2, 16, 48000, [struct.pack("<hh", i * 32, -i * 32) for i in range(600)]),
        "m24.aiff": aiff(1, 24, 22050, [struct.pack(">i", (i - 150) * 4096 * 256)[:3] for i in range(300)]),
        "f32.wav": wav(1, 32, 32000, [struct.pack("<f", i / 128) for i in range(100)], fmt=3),
        "short.wav": wav(1, 16, 44100, m16[:400], promise=2000),
        "empty.wav": wav(1, 16, 44100, []),
        "bad.wav": b"this is no wave\n",
    }
    for name, data in files.items():
        (out / name).write_bytes(data)
    print(f"wrote {len(files)} files into {out}")


if __name__ == "__main__":
    main()
