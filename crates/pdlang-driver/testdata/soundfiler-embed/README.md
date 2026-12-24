# soundfiler embedded reads (docs/DESIGN-soundfiler.md section 9, step 1)

`p317_play.pd` (from `p317_play.spec` through `tests/tools/mkprobe.py`) is the audible probe of an embedded read: a
loadbang `[read -resize ../snd/m16.wav t(` into `soundfiler` resizes table `t` (declared 155944 points) to the
file's 1000 frames, the info list's rate over the frame count (44100 / 1000 = 44.1 Hz) drives a `phasor~`, `*~
1000` and `tabread4~ t` play the table, and the info list, the rate and the size are printed.

No sound file is committed: `tests/tools/gen_sounds.py DIR/snd` writes `m16.wav`. A row
is laid out as `DIR/p317_play/p317_play.pd` beside `DIR/snd/` (the patch reads `../snd/m16.wav`, from its own
folder in Pd and in pdlang's search) and compared with libpd by

    ci/container.sh run python3 tests/tools/plibpd.py --rows ROWS --mode <libpd|pdlang> --bin <pdlang> \
        --pdlang-arg=-fembed-files

Gating the soundfiler rows in a leg (which then generates the sounds in the leg) is the design's step 2; the gated
proof of step 1 is the driver test `an_embedded_read_fills_the_table_from_the_file`
(`crates/pdlang-driver/src/driver/tests.rs`), which compiles this probe.
