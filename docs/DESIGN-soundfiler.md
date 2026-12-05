# pdlang design: `soundfiler read` in libpd and pdlang mode

`soundfiler read` loads a sound file into one or more tables. Four FFT corpus patches (I04.noisegate, I05.compressor,
I06.timbre.stamp, I07.phase.vocoder) take their only signal from such a table, so none of them renders without it. This
design follows the operator's requirements for this case (tolerant accept, strict warnings, D125):

- the object loads the file through a host function, `pdlang_host_load`;
- embedding the file at compile time is opt-in only, through `--embed-file=<file>` or `-fembed-files`;
- the object imports the host function only when the patch reads a file.

hvcc mode keeps its refusal: hvcc rejects `soundfiler` (ERROR_UNKNOWN_OBJECT). `write` is out of scope here. Pd's source
is cited as `src/<file>.c` at f009fd8d (`sh harness/pd_src.sh`). The probes are the `psf_*` rows of the compliance test
suite, `tests/cases/soundfiler.mk` (what each pins is in its comments; the patches `tests/patches/soundfiler/psf_*.pd`,
committed, their generator kept outside this repository; the sound files from `tests/tools/gen_sounds.py` at build
time). Their first libpd results are in the loop's `.10km/evidence/cycle293-worker3-lklr70jq/probes-libpd/` (`<row>.txt`
is Pd's console, `<row>.f32` the render).

## 1. Pd's behaviour

`soundfiler_read` is `src/d_soundfile.c:1248-1504`. `soundfiler_new` (1142) makes a float outlet (frames) and a
second outlet (info). The method parses flags, finds the tables, opens the file, resizes, reads and zeroes, all
synchronously in the message call. It ends at `done:` (1498), whatever happened, with
`outlet_soundfileinfo(x_out2, &sf)` (1502; the list is built at 94-104) and then
`outlet_float(left, framesread)` (1503). So the **info list comes first, then the frame count**, in every case,
failures included. The probe traces below are verbatim (libpd's banner dropped; each `get-T-K` line holds the points
from index K). Every line of a load-time read is at logical time 0, `pd_time: ms=0.000000000` in each `<row>.times`.
The table is filled before the first DSP tick.

**Flags** (1264-1338): `-skip <n>` (frames to skip, n >= 0), `-resize`, `-maxsize <n>` (sets the cap and implies
`-resize`, 1325), `-ascii`, `-raw <header> <channels> <bytes> <b|l|n>`, and a type name (`-wave` `-aiff` `-caf`
`-next`, through `soundfile_findtype`). Any other flag, a missing file name or more than 64 tables (`MAXSFCHANS`)
goes to `usage:` (1493). The task's `-nframes` exists only for `write` (`soundfiler_dowrite`). A file name ending in
`.txt` (`ascii_hasextension`) makes an implicit `-ascii` read (1352).

| # | Behaviour | Source | Probe: trace |
|---|---|---|---|
| B1 | `-resize` makes the table the file's length, whether the table was smaller or larger | 1407-1431 (`garray_resize_long`) | `psf_resize_up` (10 points) and `psf_resize_down` (5000): `info: 44100 44 1 2 l` / `frames: 1000` / `size: 1000` / `get-t-0: -0.78125 -0.773438 -0.765625` / `get-t-997: 0.757812 0.765625 0.773438` |
| B2 | Without `-resize`, the table keeps its size: a short table gets the first frames; a long one is zeroed past the file, overwriting its `#A` data | 1433-1435, 1472-1479 | `psf_noresize_short` (10): `frames: 10` / `size: 10`; `psf_noresize_long` (2000, `#A` 9s at 995..1004): `frames: 1000` / `size: 2000` / `get-t-997: 0.757812 0.765625 0.773438 0 0 0` |
| B3 | `-maxsize n` caps the resize. It posts first, then resizes | 1318-1327, 1410-1415 | `psf_maxsize`: `error: [soundfiler] read: truncated to 500 elements` / `frames: 500` / `size: 500` |
| B4 | A missing file posts the C error. Both outlets still fire (info `0 0 0 0 l`, frames 0) and the table is untouched | 1399-1404, `object_sferror` 107-115 | `psf_missing`: `error: [soundfiler] read: ../snd/nofile.wav: No such file or directory` / `info: 0 0 0 0 l` / `frames: 0` / `size: 10` / `get-t-0: 7 7 7 0` |
| B5 | An unreadable header does the same with `soundfile_strerror`'s text | 76-91 | `psf_badheader`: `error: [soundfiler] read: ../snd/bad.wav: unknown header format`, outlets and table as B4 |
| B6 | An unknown table name stops before the file is opened: no table changes, not even the ones that exist | 1360-1366 | `psf_nosuchtable`: `error: [soundfiler] read: nope: no such table`, outlets and table as B4 |
| B7 | Channel `i` goes to table `i`. Extra channels are dropped. Tables past the channel count are resized like the others and zeroed | 1461 (`soundfile_xferin_words`, `nchannels = min`), 1481-1488 | `psf_stereo2`: `info: 48000 44 2 2 l` / `frames: 600` / `get-a-1: 0.000976562 0.00195312` / `get-b-1: -0.000976562 -0.00195312`; `psf_stereo1`: the left only; `psf_mono2`: `size-b: 1000` / `get-b-0: 0 0 0` (its `#A` 5s cleared) |
| B8 | Tables of different sizes without `-resize` switch `-resize` on | 1371-1375 | `psf_difflen`: `arrays have different lengths, resizing...` / `frames: 1000` / `size: 1000` / `size-b: 1000` |
| B9 | With no table, the frame count comes from the header and nothing is read | 1438-1447 | `psf_notable`: `info: 44100 44 1 2 l` / `frames: 1000` |
| B10 | `-skip n` starts at frame n. The resize is to the frames left | `open_soundfile_via_canvas(.., skipframes)` 427-437 | `psf_skip`: `frames: 900` / `size: 900` / `get-t-0: 0 0.0078125` (file frames 100 and 101) |
| B11 | Samples become floats exactly. 16 and 24 bit are `SCALE * (bytes << 24 / 16 / 8)`, with `SCALE` = 2^-31 (42), so `v / 32768` and `v / 2^23`. 32-bit is an IEEE float, never an int (`d_soundfile_wave.c:288-296`). The info list gives the file's own rate, header size, channels, bytes per sample and `b` / `l`. The rate is not converted | 539-640 | `psf_aiff24`: `info: 22050 54 1 3 b` / `get-t-0: -0.0732422 -0.0727539`; `psf_float`: `info: 32000 44 1 4 l` / `get-t-1: 0.0078125 0.015625` |
| B12 | A header that promises more frames than the file holds: the table takes the promised size, the missing tail is zeroed, and a warning is posted | 1465-1471 | `psf_short`: `warning: soundfile ../snd/short.wav header promised 1000 points but file was truncated to 400` / `frames: 400` / `size: 1000` |
| B13 | A file of no frames with `-resize` resizes to 1 (`garray_resize_long` clamps n to 1, `g_array.c:1330`), which fails the `vecsize != framesinfile` check: the read fails, but the info list is the header's | 1423-1429 | `psf_empty`: `error: [soundfiler] read: resize failed` / `info: 44100 44 1 2 l` / `frames: 0` / `size: 1` / `get-t-0: 7` |
| B14 | No file name: four posts, then both outlets | 1493-1497 | `psf_usage`: `error: [soundfiler]: usage; read [flags] filename [tablename]...`, `flags: -skip <n> -resize -maxsize <n> -wave -aiff -caf -next -ascii ...`, `-raw <headerbytes> <channels> <bytespersample> <endian (b, l, or n)>`, `(-ascii flag can only be combined with -resize)`, `info: 0 0 0 0 l`, `frames: 0` |
| B15 | A relative name is searched through Pd's paths: the `declare` paths of the soundfiler's canvas and its owners first, then that canvas's own folder (an abstraction's folder for a box inside it), then the global search path (`-path`) | `canvas_open` `g_canvas.c:1940`, `canvas_path_iterate` 1969-2028 | every probe reads `../snd/<file>` from `probes/`, and the driver's working directory is the worktree |
| B16 | A read at run time resizes the table then, and the outlets fire at that tick | the same method | `psf_reread` (a host bang at sample 128): `info: 48000 44 2 2 l` / `frames: 600` / `size-again: 600`, `pd_time: ms=2.666666638` |
| B17 | The corpus chain: the info list's `$1` (the rate) into `[swap]`'s cold inlet, the frames into its hot one, `[/]` = rate / frames = the loop frequency in Hz. A `tabread4~` behind `phasor~` and `*~ frames` plays the table | - | `psf_corpus_shape`: `info: 44100 44 1 2 l` / `hz: 44.1` / `size: 1000`. `psf_play.f32` starts at frame 1 twice (`tabread4~` clamps index 0 to 1), then steps 0.91875 points per sample (44.1 Hz * 1000 / 48000) |
| B18 | A resize of an array whose save-in-patch flag is set posts `verbose(2): warning: array t: clearing save-in-patch flag` (`garray_setsaveit`) in libpd's console. A corpus array is saved with flags 2 (no save), so it does not post | 1422 | `psf_resize_up` (its array saved with flags 1): `verbose(2): warning: array t: clearing save-in-patch flag` before `info:`; the other rows' arrays are flags 0 and post nothing (the flags-1 run of every row: `probes-libpd-flags1/`, otherwise the same lines) |

The corpus files decode as: `bell.aiff` mono 16-bit 48000 Hz, 169735 frames; `voice.wav` mono 16-bit 48000 Hz, 67569
frames; `voice2.wav` the same, 42531 frames. A copy laid out as `<dir>/I05/I05.pd` beside `<dir>/sound/` finds
`../sound/bell.aiff` in libpd: no soundfiler post (evidence `fx/I05.err`; its only post is the missing `output~`,
which needs Pd's `extra/` on the path).

## 2. The ABI: `pdlang_host_load`

The operator's ABI (ESC38, 2026-11-25). The host allocates for a `-resize` read: there is no compile-time cap.

```c
typedef struct {
    float   *data;      /* in: the table's block (fixed size), or NULL (-resize: the host allocates)
                           out: where the points are */
    uint32_t capacity;  /* in: floats in data (0 when data is NULL); out: floats in data */
} pdlang_table_buf;

typedef struct {        /* exactly what Pd's outlets send; the host fills it on success and on failure */
    uint32_t frames;    /* frames outlet */
    float    sample_rate;
    int32_t  header_size, channels, bytes_per_sample, big_endian;   /* info outlet (B11) */
} pdlang_load_result;

int32_t pdlang_host_load(void *ctx, const char *dir, const char *name,
                         uint32_t skip,        /* -skip n: frames skipped at the file's start (0 if absent) */
                         uint32_t max_frames,  /* -maxsize n: most frames a -resize read keeps (UINT32_MAX if absent) */
                         int32_t ntables, pdlang_table_buf *tables,
                         pdlang_load_result *result);
```

- It returns 0 if the tables were written and non-zero if nothing changed. It is called only during `pdlang_init`.
- **A block** (a read without `-resize`): the host writes min(file, capacity) frames and zeroes the rest. **NULL**
  (`-resize`, `-maxsize`, or Pd's mixed-length rule B8, which the compiler sees): the host allocates n = min(file,
  max_frames) floats, writes them and returns data and capacity = n. It owns every buffer it allocates until it
  releases the ctx; on wasm the buffer lies in the module's linear memory.
- Channel i goes to table i (in the order the message names them). Extra channels are dropped. Tables past the file's
  channels are zeroed (or allocated).
- The host posts Pd's lines and sets `result` as Pd would: a missing or unreadable file posts the error (B4, B5) and
  gives `0 0 0 0 l`, frames 0, non-zero; a file longer than max_frames posts `truncated to n elements` (B3); a header
  that promises more than the file posts Pd's short-file warning (B12); an empty file or a failed allocation posts
  `resize failed` (B13) with the header's info and frames 0, non-zero; `ntables == 0` reads nothing and gives the
  header's frame count (B9).
- The module sends the info outlet, then the frames outlet, from `result`, whatever the return value.
- A fixed-size read writes into the module's own block. A `-resize` table keeps its own pointer and length cells,
  which start as the declared block. The module passes a copy with data = NULL, so a failed read leaves the table as
  it was; on success it stores the returned pointer and length. Its readers read both once per block.
- A second load-time read of a `-resize` table allocates again (the old buffer stays allocated until the host
  releases the ctx): accepted, with the compile-time warning `soundfile-reread`. Reads after load (B16) stay refused.

The bullets below are the rest of the contract as built (step 2).

- **Who does what.** The host opens, decodes, allocates for `-resize` and posts. The module keeps the flags (folded
  at compile time from the load cascade), Pd's B8 rule, the order of the calls and the outlets. A host decodes like
  B11. The module never parses a file (no file code on Cortex-M) and never allocates.
- **Arguments.** `name` is the file name as Pd gets it after `$` expansion, folded at compile time (module rodata).
  `dir` is the soundfiler's canvas folder relative to the root patch's (`""` at the root), so a host can follow B15;
  a host that knows one folder joins `<base>/<dir><name>`, and the OWL host uses only the base name (section 8). A
  soundfiler inside an abstraction is refused by name for now. `tables` is valid during the call only.
- **When it is called.** From `pdlang_init`, once per read in the load cascade's order (Pd's `canvas_loadbang`,
  `g_canvas.c:1138-1180`: the sub-patches' loadbangs first; DESIGN-pd-ticks.md rule G), after the ctx's cells are
  set and before the load cascade runs. The cascade then sends the result out of the soundfiler's outlets at its
  place (section 4). So a control reader that reads the table at load before the read sees the read's points (Pd's
  sees the old ones), as with embedding (section 9). The OWL calls `pdlang_init` from the patch constructor,
  outside the audio interrupt, where file access is allowed. A read at run time (B16) is refused by name.
- **Imported only when needed.** The declaration exists only in a module whose queue plan holds a host-loaded read
  (`QueuePlan::host_loads`), as with `pdlang_host_send`: every other module keeps its bytes (irdiff, section 9 "Step 2
  result"). An embedded read (section 6) imports nothing.
- **`-emit-header`** and `include/pdlang.h` declare the two structs and the import (the header only when the object
  imports it). **`--symbol-prefix`** never prefixes them: the host defines the hook, as it defines
  `pdlang_host_print`, so patches built with different prefixes share it (`ctx` tells them apart).
- **Layout.** A host-loaded table is a run-time table of the queue (DESIGN-control-runtime.md, `QueuePlan::mtabs`):
  its points are queue cells, or a ctx block of its own from 1 KB. A `-resize` table is always a block of its own,
  whose base-pointer word in the queue block the read sets to the host's buffer, plus a length cell (the
  `array size` resize's, under `pd_mtab_len_key`). A table only host reads write may be up to `MAX_TABLE_LEN` points
  (other run-time tables: 65536), and a zero table's block is cleared by a loop in `pdlang_init`. Each read has
  seven result cells (the return value, then `pdlang_load_result`'s fields, as f32).

## 3. Table sizing under K8

K8 (PLAN.md, as the operator reworded it): the module never allocates; the host allocates all memory, the
compile-time blocks at init (`pdlang_block_info` / `pdlang_init_blocks`) and the load-time buffers of `-resize`
soundfiler reads. Pd's `-resize` can grow a table at load (B1), and every corpus read does (bell.aiff is 169735 frames
into a 155944-point table, voice.wav 67569 into 62079), so the host sizes the table to the file:

- **No cap.** There is no compile-time cap, no `--max-soundfile-frames` and no `soundfile-cap` warning or deviation.
  A `-resize` table's points are the host's buffer of `min(file, maxsize)` floats.
- **A fixed-size table** (a read without `-resize`) keeps its declared size: the host writes into the module's block
  and Pd's failure rule (table unchanged, `#A` data kept) holds.
- **The length.** A `-resize` table's length is a run-time value: its length cell, the declared size before the read
  and the host's `capacity` after a read that returns 0. Its readers read the length cell and the base-pointer word
  once per block: `tabread4~` (Pd's `x_npoints`, index clamped to 1 .. npoints-3), `tabread~` and `array size` are
  built (the signal readers through the queue's run-time-table route, `eval/tabsig.rs` `mtab_buf` / `mtab_len`).
  So is `array get` with a creation onset `o` and count `c >= 0`: its list has `min(c, max(0, L - o))` points, one
  of `c + 1` lengths, so the queue generates it once per length under a branch on the length cell
  (`QSim::pd_array_get_host_q`); a count of -1 (the rest of the table) or a run-time onset or count is refused by
  name. `array sum` / `max` / `min` (any creation or run-time range) and the control `tabread` / `tabread4` read
  the length cell as a run-time operand (`QE::CellRangeL`, `QE::CellAtL`, `QE::Cell4L`: Pd's clamps against it in
  the IR; `QSim::pd_array_range_host_q`, `QSim::pd_tab_host_q`). A writer or walk of such a table (`tabwrite`,
  `array set`, `array quantile`, `array random`) and the other signal readers (`tabosc4~`, `tabplay~`, ...) are
  refused by name (section 9).
- **B13** (an empty file under `-resize`): Pd resizes the table to 1 point (`garray_resize_long` clamps 0 to 1,
  keeping point 0) and fails; the host returns non-zero with the header's info. The module then sets each table's
  length cell to 1 and keeps its points (`lower/queue_init.rs` `build_host_loads`: a non-zero return whose
  `channels` is not 0). A failed host allocation returns the same, where Pd keeps the table's size: the one case
  where pdlang's length (1) differs.

## 4. The control side

The outlets fire in Pd's order (info list, then frames) at the soundfiler's place in the load cascade. What reaches
them depends on the route:

- **Embedded (both routes).** The file is decoded at compile time, so both outlets are compile-time constants: the
  info list `sr hdr ch bps b|l` (four floats and a symbol) and the frame count. The soundfiler is a load-time message
  source. The static loadbang schedule (DESIGN-control.md section 3) and the queue's compile-time fold of the
  loadbang instant (`qsim`) fold it like a message box with those outputs. The corpus chain (B17) then folds
  `[swap] -> [/] -> [s $0-hz]` and `[s $0-size]` into the `phasor~` frequency and the `*~` scalar, which are
  constants from `pdlang_init`. If the table has no other live writer, its points are the decoded frames in rodata
  (the read-only table route), and its length is the constant `file_frames`.
- **Host-loaded (run-time queue only).** The values exist only after the host call in `pdlang_init`. The static
  schedule holds constants only, so a static-schedule patch that holds a host-loaded read **moves to the run-time
  queue**. If the queue cannot build it, the compile reports the queue's refusal. On the queue, each soundfiler's
  outlets become a dispatch target, compiled as the queue already compiles a target: the depth-first propagation
  from that outlet, with run-time f32 values (DESIGN-control-runtime.md "At compile time each dispatch TARGET").
  `pdlang_init` then runs, in Pd's order: the folded loadbang stores up to the soundfiler, the host call, the info
  body and the frames body, then the folded stores after it. The info list's endianness is a run-time symbol: one of
  two plan symbols, `b` and `l` (DESIGN-symbols.md).
- **The order rule (step 2's refusal).** Folding the rest of the load cascade at compile time is right only when no
  folded message after the soundfiler reads or writes a cell its bodies write. If one does (a `[f]` that stores the
  frames and that a later loadbang bangs), the patch is refused by name: "a load-time message after a host-loaded
  `soundfiler` (node N) uses its output; the load cascade after it is not run at run time". Lifting this means
  running the whole cascade after the first host read as one run-time body, which is a later step. The corpus does
  not need it, as far as read here. In I04-I06 the soundfiler is fed by a root loadbang, which fires after every
  sub-patch's loadbang (Pd's order), and nothing at load reads `$0-hz` or `$0-size` except the signal objects. I07's
  is fed by its own sub-patch's loadbang through `; read-sample`, and step 3 checks its chain against the rule.
- **The patches that move between routes.** A patch on the static loadbang schedule that holds a host-loaded read
  goes to the queue. With `-fembed-files` (or `--embed-file` naming its file) it stays static. I04-I07 are already
  on the queue (their message-driven `tabwrite~`s), so their route does not change. Each corpus table has other
  writers, the recorder's `tabwrite~` and `resize`, fed by the `pd insample` right inlet. That inlet is fed only by a
  root `bng` with no receive name and nothing wired into it. That is a `never-fires` source (CLI.md "Warnings"), so
  on a device the soundfiler is the table's only live writer. Whether today's dead-chain pass drops those writers or
  they keep a refusal is fft-load's finding. Step 1 makes the table-writer checks (`pd_writer_of_skip`,
  `eval/tabsig.rs`) ignore a writer that never fires.

## 5. Errors and warnings

**Run time.** Pd posts each failure (B3-B6, B12-B14). Backlog `3350024b` adds `void pdlang_host_error(void *ctx, int
code, int node, const char *what)`. Until it exists:

- A host-loaded read: the host posts Pd's lines (B3-B5, B12, B13; section 2), the module sends both outlets from
  `result` and posts nothing. The reference host posts through `pdlang_host_print_str`, so the harness trace stays
  line-exact. The OWL host reports a failure with `error(CONFIGURATION_ERROR_STATUS, ...)` (section 8).
- B8's `arrays have different lengths, resizing...` is posted by neither route (a console line with no label).

Once `3350024b` lands, the module calls `pdlang_host_error` once per failed read. The `node` is the soundfiler's,
`what` is the line Pd would post, after `error: ` (the hook adds it), and the codes are
`PDLANG_ERR_SOUNDFILE_LOAD` (the status in the low byte), `PDLANG_ERR_SOUNDFILE_CAP`,
`PDLANG_ERR_SOUNDFILE_SHORT` (B12, Pd's `warning:` line: the hook's code tells a warning from an error) and
`PDLANG_ERR_SOUNDFILE_RESIZE` (B13). The texts are Pd's, line-exact:

| Case | Pd's console (the probe) | pdlang |
|---|---|---|
| missing file | `error: [soundfiler] read: ../snd/nofile.wav: No such file or directory` | the host posts it (the reference host: `strerror` of its `fopen`) |
| bad header | `error: [soundfiler] read: ../snd/bad.wav: unknown header format` | the host |
| unknown table | `error: [soundfiler] read: nope: no such table` | compile time when the name is known (below); otherwise the module's text |
| `-maxsize` | `error: [soundfiler] read: truncated to 500 elements` | the host, before it allocates |
| short file | `warning: soundfile ../snd/short.wav header promised 1000 points but file was truncated to 400` | the host |
| empty file | `error: [soundfiler] read: resize failed` | the host |
| no file name | the four usage lines (B14) | compile time (below) |

B18's `verbose(2)` post is Pd's array logic, not soundfiler's. pdlang does not model the save-in-patch flag. A
console line enters plibpd's line-exact trace (only the by-value compare drops it), so a gated row saves its arrays
unsaved (flags 0 or 2), as the corpus does. Only `psf_resize_up` keeps flags 1, to pin B18.

**Compile time** (CLI.md "Warnings" style; every name obeys `-W<name>` / `-Wno-<name>` / `-Werror[=<name>]`):

| Name | What it means | The box it names |
|---|---|---|
| `soundfile-reread` | libpd / pdlang mode: host-loaded `-resize` reads write one table more than once at load; the host allocates for each (section 2) | the soundfiler |
| `soundfile-embedded` | a file embedded by `--embed-file` / `-fembed-files`: `embedding '<path>' (<frames> frames, <channels> channels, <bytes> bytes in the object) for table '<name>'`, one per file and table | the soundfiler |
| `soundfile-not-found` | `--embed-file` / `-fembed-files` found no file for a read with a fixed name: the read behaves as Pd's missing file (B4: outlets `0 0 0 0 l` and 0, tables untouched), and the object prints Pd's line at run time as the host would | the soundfiler |
| `soundfile-not-embedded` | `-fembed-files` and a read whose file name is not a compile-time constant (a `$1` that a run-time message sets): that read goes to the host | the soundfiler |
| `unused-embed-file` | `--embed-file=<file>` names a file that no load-time read uses | none (`pdlang: warning:`) |

Refusals (errors), each naming the soundfiler and the reason:

- A fixed table name that is not a patch table (B6). Pd posts and reads nothing, so pdlang could accept it as
  behaviour, but that patch is a mistake: refuse it until a patch needs it.
- A read with no file name, or an unknown flag (B14). Pd's usage error: also a mistake, refused the same way.
- `-ascii` and `-raw`: not in step 1 (census: 3 and 1 uses, all in Pd's own docs).
- A read at run time (B16; section 2).
- The order rule of section 4.
- `soundfiler write`.
- hvcc mode: the existing refusal, byte for byte.

## 6. Embedding

- **`--embed-file=<file>`** (repeatable). Embed this file for every load-time read whose name resolves to it. The
  match is by search: the read's name is looked up as section 1's B15 does (the `declare -path` folders of its
  canvas, then its canvas's folder, then each `-I` in order: the order pdlang already uses for abstractions,
  `pdtree.rs` around 1001, DESIGN-parser.md section 2.20), and the result must be the same file as `<file>`. `<file>`
  itself is relative to the current directory, as clang's inputs are. A file that does not exist is an error:
  `pdlang: error: no such file: '<file>'`.
- **`-fembed-files`.** Embed every file that a load-time read names with a fixed path, found by the same search. A
  read whose file is not found gets `soundfile-not-found`. `-fno-embed-files` turns it off, and the last of the two
  wins.
- **A fixed path** is a name that the compile-time fold of the load cascade gives as a constant. The corpus's
  `[../sound/bell.aiff( -> [t a b] -> [pack s s] -> [read -resize $1 $2(` is fixed once fft-load's folds take
  `pack s s` with symbols. Without either option, every read goes to the host. Embedding is never implicit.
- **The decoder.** At compile time, a Rust reader (driver crate, `driver/soundfile.rs`) for what the census needs:
  WAVE PCM 16 / 24 bit, WAVE float 32 (and `WAVE_FORMAT_EXT` around them), AIFF 16 / 24 bit, AIFC `NONE` / `sowt` /
  `fl32`. Each follows B11's arithmetic, so the floats are bit-exact with Pd's. CAF, NeXT, 64-bit float and 8-bit
  files are refused by name until a patch needs them. The warning gives the size in the object:
  `frames * tables * 4` bytes.
- **What the object holds.** With the soundfiler as the table's only live writer, the table is a read-only table: its
  points are the decoded frames in a private constant global (rodata, on the OWL in flash), its length the constant
  `min(file_frames, maxsize)`, and its zeroed tail past the file (B2) is part of the constant. A table that another
  writer writes too gets a ctx block, filled from that constant in `pdlang_init` at the read's place in the cascade.
  The outlets are constants (section 4). `-MD` lists every embedded file, so `make` rebuilds when it changes.

## 7. The harness

- **Decoding: a small C reader, not the image's Pd readers.** `examples/host-c/pdlang_soundfile.c` (new) decodes a
  file held in memory (`pdlang_sf_decode(bytes, n, skip, max_frames, tables, ntables, result)`) with B11's
  arithmetic. A wrapper reads a file into memory and fills `pdlang_host_load`. Linking libpd.a's readers into the
  pdlang side would compare Pd's decoder with itself. It would also pull Pd's runtime (`canvas_open`, `sys_*`,
  `post`) into a shim meant to stand for a device host. A host has to ship its own decoder anyway (the OWL in
  section 8, a user's C host), and this one is the reference. The probes pin it against libpd: their table values
  are printed exactly.
- **The pdlang host.** `harness/pdlang_param_shim.c` (`harness/plibpd.py:494`) gets `pdlang_host_load`, built from
  that reader when the object imports it. plibpd adds a link object as it does for externals (`ext_link_objects`).
  The shim takes its base folder from the environment, `PDLANG_FILE_DIR`: plibpd sets it to the row's folder, the
  patch's own folder, because Pd resolves relative to the canvas (B15). On a failed status the shim prints Pd's line
  (section 5's table) through the same print path that `pdlang_host_print` writes. The trace compare then sees
  Pd's post at the same place (AGENTS.md section 6: console posts enter the trace).
- **Both sides find `../sound/`.** plibpd renders `<rows>/<row>/<row>.pd`. libpd resolves `../sound/bell.aiff` from
  the patch's folder, so the sound folder is `<rows>/sound/`. The outcome copies are laid out so:
  `$SCRATCH_DIR/fft/I05L/I05L.pd` and `$SCRATCH_DIR/fft/sound/` (a copy of the corpus's `pd-docs/sound/`). The
  pdlang host joins `PDLANG_FILE_DIR` + `dir` + name, so it finds the same file. With embedding the compiler's
  search (section 6) starts at the same folder. The rows file lists `<row>/<row>.pd` only (AGENTS.md section 6), so
  `sound/` is never a row. I05's `declare -stdpath ./` comes before the canvas folder in B15's order. It names
  Pd's library folder, which holds no `../sound/`, so it does not change what is found (measured: no post in libpd
  with this layout).
- **Gate rows.** The `psf_*` probes are rows of the compliance test suite (`tests/cases/soundfiler.mk`, the host
  route in libpd and pdlang mode), with `snd/` generated under the suite's build folder by `tests/tools/gen_sounds.py`
  and each patch rendered on both sides from a copy beside it (`tests/rules.mk` "Sound-file patches"), so no
  recorded sound is committed. `tests/tools/render.sh` links the reference `pdlang_host_load` and sets
  `PDLANG_FILE_DIR` to the copy's folder, as plibpd does.

## 8. The OWL host

OwlProgram (`$PDLANG_OWLPROG_SRC`, read only) holds resources by name (`LibSource/Resource.h`):

- `Resource::open(name)` (`LibSource/Resource.cpp:24`) asks the firmware (`OWL_SERVICE_LOAD_RESOURCE`) for a
  resource. If the storage is memory-mapped, it returns a pointer to the data in place. `Resource::load(name)` (36)
  copies the data into RAM if it is not mapped. `Patch::getResource(name)` (`Source/Patch.cpp:99`) wraps `load` and
  reports a missing one as `error(CONFIGURATION_ERROR_STATUS, "Missing Resource")`. `Resource::destroy` frees it.
- A resource's name is 24 bytes with a NUL, so at most 23 characters (`Tools/makeresource.py:101-104`). The user
  stores the file as it is, under its base name (`bell.aiff`, 9 characters), with the firmware's resource upload.
  `makeresource.py -w` would turn a WAV into a wavetable, which is not what the reader expects.
- The pdlang wrapper (`PdlangSource/PdlangPatch.cpp`, OwlProgram's) calls `pdlang_init` in its constructor (line 86).
  There, outside the audio callback, `pdlang_host_load` would:
  1. take the base name of `name` (the part after the last `/`);
  2. call `Resource::open`;
  3. decode its bytes with `pdlang_sf_decode` (the same portable C as section 7: no libc file I/O, no allocation);
  4. call `Resource::destroy`.
  A missing resource returns non-zero and reports the error as `getResource` does. The table blocks
  are pdlang's (host-placed by `pdlang_block_info`, in SDRAM for a 679 KB table).
- `FaustSource/WaveReader.h` (`WaveResourceReader`, 235) reads only the canonical 44-byte WAVE header, then copies
  the data with `new char[]` and converts nothing. It shows the resource pattern but is not the decoder.
- The OWL build is the operator's (D6): the design gives the wrapper's code to OwlProgram as a patch in step 3's
  evidence; Workers do not change OwlProgram.

## 9. Census and build steps

**Census** (counts only; box text is not committed; script and output in the loop's
`.10km/evidence/cycle293-worker3-lklr70jq/census.py`, `census.txt`). A message box wired into a soundfiler is
classed by its `read` / `write` part.

| Basis | .pd files | files with soundfiler (help files) | boxes | `read` messages | `read` forms |
|---|---|---|---|---|---|
| FFT corpus (`tests/fixtures/fft-corpus`) | 25 | 4 (0) | 5 | 5 | all `read -resize $1 $2`, 1 table each |
| ELSE (`pd-libs/pd-else`) | 1592 | 10 (3) | 11 | 3 | `$` file name 3; `-resize` 1, `-skip` 1; tables 0: 1, 1: 2 (+2 `write`) |
| cyclone (`pd-libs/pd-cyclone`) | 201 | 7 (6) | 8 | 1 | `$` file name, no table |
| OWL PatchLibrary (`$PDLANG_PLIB_SRC`) | 120 | 0 | 0 | 0 | - |
| FascinationMachine (`$PDLANG_FM_SRC`) | 30 | 0 | 0 | 0 | - |
| Pd 0.56-5 `doc/` (for scale) | 348 | 43 (10) | 63 | 55 | fixed name 31, `$` 24; `-resize` 33, 2 tables 4, `-ascii` 3, `-raw` 1 (+14 `write`) |

The FFT corpus, read by hand with a wire lister in scratch:

| Patch | Table (declared) | File at load | Frames | The read's source |
|---|---|---|---|---|
| I04.noisegate | `$0-sample` (155944) | `../sound/bell.aiff` | 169735 | root `[loadbang]` -> file message -> `pd insample` -> `[route bang]` -> `[t a b]` / `[symbol $0-sample]` -> `[pack s s]` |
| I05.compressor | `$0-sample` (155944) | `../sound/bell.aiff` | 169735 | the same |
| I06.timbre.stamp | `$0-sample1` (155944), `$0-sample2` (62079) | `bell.aiff`, `voice.wav` | 169735, 67569 | the same, twice |
| I07.phase.vocoder | `$0-sample` (62079) | `../sound/voice.wav` | 67569 | `pd insample`'s `[loadbang]` -> `[; read-sample ../sound/voice.wav(` -> `[r read-sample]` -> `[pack s s]` |

Each patch also has two more file messages that only a click sends (dead on a device), a `tabread4~` reader per
table, and the dead recorder writers of section 4. Every read is a load-time `-resize` read that grows its table
(section 3). The operator's survey count (77 patches with file input) is not reproduced from this basis:
`soundfiler` alone is in 17 library files (9 of them help files) and in no OWL patch. The 77 likely counts other file
forms too (`openpanel`, `text define` / `qlist` reads, `readsf~`).

**Ranking.** The corpus needs: load-time reads only, `-resize`, one table, fixed paths after the fold, mono 16-bit
WAVE and AIFF, `tabread4~` readers. Embedding needs no ABI, no harness host and no route change, so it is the
shortest way to a corpus render. It also gives the host path its bit-exact reference decoder. The host path is the
operator's first requirement and the only one that serves the OWL with files the user changes without a rebuild.
It comes second.

**Step 1: embedded reads (seam, about 150 tool calls).** Owned: `crates/pdlang-driver/src/driver/soundfile.rs`
(new, the decoder), `driver/opts.rs` (the two options), a new `crates/pdlang-control/src/control/soundfiler.rs`
(parse the `read` message, fold the outlets as constants), the soundfiler hooks in `control/plan.rs` and
`lower/eval/tabsig.rs` (`table_of` takes the decoded frames as the table's data), the soundfiler row in
`docs/STATUS.md` (and `docs/OBJECTS.md` regenerated), the warning rows in `docs/CLI.md`, tests. DoD:
(1) `--embed-file` / `-fembed-files` with search B15 and the `-MD` entries;
(2) unit tests of the decoder on `gen_sounds.py`'s files: bit-exact with the probe values;
(3) the `psf_*` rows except `psf_reread` compile with `-fembed-files` in both pd modes, and their traces are
line-exact with libpd through `plibpd.py` (B4-B6 and B13-B14 as the section 5 refusals or warnings: name each);
(4) I05L with fft-load's lifts and `-fembed-files` reaches its next refusal or renders, pinned in the report;
(5) a patch with no soundfiler is unchanged (irdiff both pd modes `differing-outside-new=0`);
(6) hvcc mode unchanged.

As built, step 1 differs from the plan above in three points. The search is the root file's folder, then each `-I`
folder in order; a `soundfiler` inside an abstraction instance is refused by name ("embedding a read inside an
abstraction is not built"), and `declare -path` and the abstraction folders come with step 2. The `-MD` entries of
embedded files move to step 2 too. And the read's name comes from a small model of the load cascade
(`control/soundfiler.rs`, `load_reads`: `loadbang`, message boxes with their `$N` and `;` parts, `trigger`, `route`,
`pack`, `symbol`, `send` / `receive`), run on the loaded patch before the lowering, so a corpus chain resolves on
either route. The compile then does Pd's read at compile time: each table the read writes becomes its `#X array`
with the read's size and points (so every reader sees a table nothing writes), the `soundfiler` becomes a load-time
source of constants (Pd's posts as `print` lines, the info list, the frames), and a message box whose only targets
are embedded soundfilers sends a bang. Neither route needs a change of its own beyond that source. Two limits
follow: a control reader that reads the table at load before the read sees the read's points (Pd's sees the old
ones; not checked yet), and a table another object writes keeps that writer's refusal (no ctx block filled from the
constant yet). A soundfiler that
may get a message after load (a receive the host can send to, a timing object, a GUI box with a receive name) is
refused by name.

**Step 1 result.** The `psf_*` probes through `harness/plibpd.py --pdlang-arg=-fembed-files`, in libpd and pdlang
mode alike: `traces 16 line-exact, 2 differ`, 4 refused (evidence
`.10km/evidence/cycle294-worker1-zw8emizm/plibpd_{libpd,pdlang}.log`). Line-exact: every row of B1-B5, B7, B9-B13
and `psf_play` (inf dB). The two that differ are Pd's posts pdlang does not make: `psf_difflen`'s `arrays have
different lengths, resizing...` (B8; a console line with no label, which a `print` line cannot be) and
`psf_resize_up`'s `verbose(2)` line (B18, not modelled, section 5). Refused by name: `psf_nosuchtable` (B6),
`psf_usage` (B14) and `psf_reread` (B16, a read at run time). `psf_corpus_shape` (B17, the corpus chain on the static
schedule) is line-exact in both pd modes since the static schedule carries symbols at load (`symbol`, `pack s s`, the
`[read -resize $1 $2(` box; DESIGN-control-runtime.md "Symbols at load"), and an embedded `soundfiler` is a target of
that schedule: `info: 44100 44 1 2 l` / `hz: 44.1` / `size: 1000` (evidence
`.10km/evidence/cycle306-worker2-q9yovy7v/dod3/`); its queue form `psf_play`, the same chain into a `tabread4~`,
renders too. The audible probe
`crates/pdlang-driver/testdata/soundfiler-embed/p317_play` is inf dB in both modes. I05L with `-fembed-files` and `-I` Pd's
`extra/` (`blockers.py`, both pd modes, the same six rows): (1) `expr` (node 1048590) live control in the reblocked
region; (2) `tabread4~` (node 2097156) over `1001-sample`, which `s 1001-sample` (node 11534359, the recorder's
`resize`) sends a message to; (3)-(4) the Hann table's writer sorted before its reader (B112 (a)); (5) `tabwrite~`
(node 11534358), the recorder; (6) `block~` (no `adc~` with a block unit). No `soundfiler` row: the read embeds
`../sound/bell.aiff` (169735 frames, 678940 bytes). The first refusal after `expr` is the recorder's `resize`.
The recorder chain (`samplerate~ -> [* 2] -> [resize $1( -> [s $0-sample]` and the `tabwrite~`, fed only by the
root `bng` that nothing feeds) is not dropped by the `never-fires` pass: a chain is dropped only when it holds a box
the class check refuses, and `tabwrite~`, `samplerate~` and `s` all pass it; `tabwrite~` and a send to a table name
are not counted as reactive boxes either, so the fixpoint keeps them live. Step 2 (or a never-fires change) needs
to count a table writer whose every control input is dead as dead, or make the writer checks of `control/prims.rs`
and `lower/eval/tabsig.rs` skip it; step 3 then needs I04's and I06's two-table and I07's `; read-sample` reads,
which the model already follows.

**Step 2: host-loaded reads (seam, about 150).** Owned: the import and the `pdlang_load_result` in the ctx module
(`lower/` host imports, `-emit-header`), the run-time table block and length word (`lower/rt.rs`, queue init),
`tabread4~`'s length-word read, the dispatch targets of section 4 (`control/build_queue.rs`), the order refusal,
`--max-soundfile-frames`, `examples/host-c/pdlang_soundfile.c` (new) and a stub, `harness/pdlang_param_shim.c` plus
`harness/plibpd.py` (`PDLANG_FILE_DIR`, the link object), the rows `harness/testdata/soundfiler-pd/`, DESIGN-compat.md's
`soundfile-cap` row, STATE-ABI.md's section. DoD:
(0) from step 1: the `-MD` entries of embedded files, and the search's `declare -path` and abstraction folders;
(1) the same rows without embedding, line-exact and inf dB with libpd (`psf_play`);
(2) I05L renders on the host route at >= 90 dB with libpd, or its next refusal is named;
(3) a module without a host read is byte-identical (no import);
(4) the cap overflow probe posts once;
(5) `--symbol-prefix` leaves the hook unprefixed (unit test).
The operator's ABI (section 2) dropped the cap: `--max-soundfile-frames`, the `soundfile-cap` row and DoD (4) are
gone, and the `soundfile-reread` warning is new.

**Step 2 result** (as built). A load-time read the compile does not embed becomes a host read
(`control/soundfiler.rs` `host_reads`, after `embed_reads`, the same load cascade model): the `soundfiler` box
becomes `__soundfiler_host` with its reads, a patch holding one goes to the run-time queue (`control/plan.rs`), the
queue's init target sends each read's result out of the box's outlets (`QSim::pd_host_load_q`; seven result cells per
read, `QueuePlan::host_loads`), and `pdlang_init` calls `pdlang_host_load` for each read after the cells are set
(`lower/queue_init.rs` `build_host_loads`). The read's tables are run-time tables (`pd_mtab_init`); a `-resize` one
is a block of its own with a length cell, and a 0 return stores the host's pointer and length there. The reference
host is `examples/host-c/pdlang_soundfile.c` (its decoder unit-tested against `driver/soundfile.rs`), linked by
`harness/plibpd.py` when an object imports the hook, `PDLANG_FILE_DIR` the row's folder.

The `psf_*` probes without embedding (copied to `$SCRATCH_DIR/psf/<row>/<row>.pd`, `gen_sounds.py
$SCRATCH_DIR/psf/snd`, `ci/container.sh run python3 harness/plibpd.py --mode <mode> --bin <release pdlang> --rows
<rows> --work $SCRATCH_DIR/psfw-<mode> --jobs 8`), libpd and pdlang mode alike (evidence
`.10km/evidence/cycle315-worker2-hoz64nin/plibpd_{libpd,pdlang}.log`): 23 rows, `traces 6 line-exact, 0 differ`, 17
refused, `psf_play` inf dB. Line-exact: `psf_noresize_short`, `psf_noresize_long` (B2: fixed tables written by the
host), `psf_notable` (B9), `psf_corpus_shape` (B17's chain, the info list's run-time rate into `[swap] [/]`),
`psf_play` (the same chain into a `tabread4~` over the host's buffer: inf dB) and `psf_loadtwice` (two load-time
`-resize` reads of one table, which warns `soundfile-reread`). Refused by name: `psf_nosuchtable` (B6), `psf_usage`
(B14), `psf_reread` (B16, a read after load), and the 14 other rows at a control reader of a table a host `-resize`
read sizes: `a control reader or writer of table T, whose length and points a host-loaded soundfiler read -resize
sets at load, is not built` (`array get` over `psf_resize_down`, `psf_skip`, `psf_stereo1`, `psf_mono2`,
`psf_missing`, `psf_badheader`, `psf_empty`, `psf_difflen`), or the same reader's earlier check against the declared
size, `array get over an empty range` (`psf_resize_up`, `psf_short`, `psf_maxsize`, `psf_aiff24`, `psf_float`,
`psf_stereo2`: `array get t 997 3` over a 10-point declaration). With `-fembed-files` the rows are as step 1 left
them (17 line-exact, 2 differ, 3 refused; `plibpd_embed_{libpd,pdlang}.log`). A module without a host read is
unchanged: `irdiff_mode.sh` libpd and pdlang `--allow-lift` `differing-outside-new=0` (psf_play lifted, psf_reread's
refusal moved), hvcc `differing-outside-new=0` (`irdiff_{libpd,pdlang,hvcc}.log`).

**The next blocker** is a control reader (`array get`, control `tabread`, `array sum`, ...) of a table whose length a
host `-resize` read sets: its output's length or its index clamp depends on the run-time length, which the queue's
readers take as a compile-time constant (`QSim::mtab`; `pd_array_spec` checks `array get`'s range against the
declared size first). Then: a host read inside an abstraction (`dir`), `tabosc4~` / `tabplay~` over a host-sized
table, the render ABI's `-resize` (refused by name: no blocks), I05L on the host route, and gate rows: a `tests/` row
needs the compliance suite's host to link the reference `pdlang_host_load` and to find `snd/`.

**Step 3a result** (control readers of a host-sized table, as built). `array get` with a creation onset `o` and
count `c >= 0` over a table a host `-resize` read sizes is built in both pd modes (section 3, "The length"): the
`c + 1` lists of Pd's range (`array_rangeop_getrange`, `src/x_array.c:553-590`), one per length under a branch on
the table's length cell, the empty list a bang; `pd_array_spec` skips its declared-size range check for such a table
and refuses a count of -1 (`... with no count or a negative one (the list's length is then the table's run-time
length)`), a count past 255 and a run-time onset or count by name. B13 now sets the length cells to 1 (section 3).
Unit tests: `control/sfhost_get_tests.rs` (a file shorter than the range, an onset past or at the end, the exact
fit, a 1-point table, two tables of one read, the refusals). The `psf_*` probes without embedding (as in step 2,
the setup script `.10km/evidence/cycle316-worker2-2bdpyncx/psf.sh`; `psf_reread.events` left out), libpd and
pdlang mode alike (evidence `.10km/evidence/cycle316-worker2-2bdpyncx/plibpd_{libpd,pdlang}.log`): 23 rows, `traces
18 line-exact, 2 differ`, 3 refused, `psf_play` inf dB. Line-exact now also: `psf_resize_down`, `psf_skip`,
`psf_stereo1`, `psf_mono2`, `psf_missing`, `psf_badheader`, `psf_empty` (B13: `size: 1`, `get-t-0: 7`),
`psf_short`, `psf_maxsize`, `psf_aiff24`, `psf_float`, `psf_stereo2`. The two that differ are the Pd posts of step
1: `psf_difflen`'s `arrays have different lengths, resizing...` (B8) and `psf_resize_up`'s `verbose(2)` line (B18).
Refused by name: `psf_nosuchtable` (B6), `psf_usage` (B14), `psf_reread` (B16). With `-fembed-files`: 17
line-exact, 2 differ (the same two), 4 refused (B6, B14, B16 and `psf_loadtwice`'s second read, "more than one
load-time message into one `soundfiler` is not built (one read is embedded)"; `plibpd_embed_{libpd,pdlang}.log`).
A module without a host read is unchanged: `irdiff_mode.sh` libpd and pdlang `--allow-lift`: the only differing row
is `psf_play` (drv, ctx, arm), whose `pdlang_init` gains B13's length store (`psfplay_ctx.diff`); hvcc
`differing-outside-new=0` (`irdiff_{libpd,pdlang,hvcc}.log`). The reference host's chunk walk stops at a chunk past
the file's end, so a 32-bit `size_t` cannot wrap (`examples/host-c/sf_chunk_test.c`, run natively and on wasm32 by
`examples/host-c/build.sh`; on wasm32 the old walk read one such file wrongly and looped on another,
`chunk_{old,new}.log`).

**The next blocker** is the other control readers of a host-sized table: `array sum` / `max` / `min` (a
`CellRange` whose count `min(c, max(0, L - o))` is a run-time value, its constant `len` the bound `o + c`; a count of
-1 needs a run-time bound), control `tabread` / `tabread4` (an index clamped to the run-time `L - 1`), `array get`
with a count of -1, and writers (`tabwrite`, `array set`). They take the table's length as a compile-time constant
(`QSim::mtab`, which refuses them by name). Then the rest of step 2's list: a host read inside an abstraction,
`tabosc4~` / `tabplay~` over a host-sized table, the render ABI's `-resize`, I05L on the host route, and gate rows.

**Step 3b result** (the scalar control readers of a host-sized table, as built). `array sum` / `max` / `min` and
the control `tabread` / `tabread4` over a table a host `-resize` read sizes are built in both pd modes. Three queue
expressions take the table's length as a run-time operand, its length cell: `QE::CellRangeL` (the `CellRange` loop,
the onset clamped to `0 .. L` and the count to `0 .. L - onset` in the IR, `array_rangeop_getrange`,
`src/x_array.c:553-590`), `QE::CellAtL` (`tabread_float`'s `(int) f` clamped to `0 .. L - 1`, `src/d_array.c:804-821`)
and `QE::Cell4L` (`tabread4_float`, its clamps against `L`; the queue branches to 0 when `L < 4`, the value through
a cell of the box). Each reads the points from the table's block, whose base the host's read set. A creation onset
and count fold to Pd's `(int)` values (a negative count is a count of 2^31, the rest of the table); a run-time one
goes through `pd_array_index` with 2^31 as its bound, so the IR's clamps against `L` do the rest. The IR of a table
no host read sizes is unchanged: it keeps `CellRange` / `CellAt` / `Cell4` with a constant length. Still refused by
name, the text saying why (`QSim::mtab`): a writer or walk (`tabwrite`, `array set`, `array quantile`, `array
random`), whose index or range is clamped to a compile-time length, and `array get` with a count of -1. Unit tests:
`control/sfhost_range_tests.rs` (a file shorter than the range, an onset at or past the end: sum 0, max / min -1 and
-1e30 / 1e30; the exact fit, a count of -1 and none, a run-time onset and count; `tabread` at -3, `L - 1`, `L` and a
fraction, `tabread4` at its ends and over fewer than 4 points; the refusals; a declared table's plan has none of the
three).

New rows `psf_sum`, `psf_maxmin`, `psf_range_rt`, `psf_tabread` (`gen_probes.py` `readers_row`; Pd's console:
`.10km/evidence/cycle317-worker2-n4w8d35v/pdref/`). The `psf_*` probes without embedding (setup script
`.10km/evidence/cycle317-worker2-n4w8d35v/psf.sh`, `psf_reread` left out; `ci/container.sh run python3
harness/plibpd.py --mode <mode> --bin <release pdlang> --rows <rows> --work <dir> --jobs 8`), libpd and pdlang mode
alike (`plibpd-{libpd,pdlang}.log` there): `26 rows: 1 audible (1 >= 90 dB), 23 silent on both sides, 2 refused, 0
error; traces 22 line-exact, 2 differ`. The four new rows are line-exact; the old 22 are as step 3a left them (18
line-exact; `psf_difflen` B8 and `psf_resize_up` B18 differ; B6 and B14 refused). A module without a host read is
unchanged: `irdiff_mode.sh` libpd and pdlang `--allow-lift` and hvcc, default rows, `differing-outside-new=0` with
no differing row (`irdiff_{libpd,pdlang,hvcc}.log`); over `--sel 'soundfiler|tabread|tabread4|array'` the only
differing rows are the four new ones (`irdiff_sel_{libpd,pdlang}.log`). `ci/gate.sh fmpd-gate` passes, 0 moved.
The FFT corpus on the host route (`census_i.sh`, `census/`) stops where it did: I04, I05 and I06 at `__soundfiler_host`
inside a signal sub-patch (a table written at run time is not built there), I07 at class `soundfiler` is not lowered
(its read fed by `[r read-sample]`). None reaches a scalar reader.

**The next blocker** (lifted by step 4, below) was the corpus's read inside a signal sub-patch: I04-I06's `[pd insample]` holds the
`soundfiler` beside an `adc~` -> `tabwrite~` of the same table (the record path, dead on a device), which
`control/prims.rs` `pd_mtab_add` refuses; then I07's send-fed read. The other control readers stay as listed above:
writers and walks of a host-sized table, `array get` with a count of -1, `tabosc4~` / `tabplay~` over it, a host read
inside an abstraction, the render ABI's `-resize`, and gate rows.

**Step 4 result** (the FFT corpus's reads on the host route, as built). Two refusals are lifted, libpd and pdlang
mode; hvcc mode is unchanged.

- A host-loaded read inside a sub-patch of a patch with a signal sub-patch is built: a `__soundfiler_host` box's tables
  the host writes during `pdlang_init`, before any DSP tick, so a nested canvas's place in Pd's DSP sort cannot order
  its writes; its outlets send in the load cascade, in Pd's order. A control table writer there is built as at the
  root (`control/prims.rs` `pd_mtab_add` has no nesting test: a control write runs between DSP ticks wherever its box
  sits, `DESIGN-control-runtime.md` section 50, `sfhost_sigsub_tests.rs` `another_writer_there_is_built`), and a live second
  writer of the same table (a `tabwrite~` a `loadbang` starts) keeps the second-writer refusal; I04's record chain (a
  `bng` nothing feeds into `tabwrite~`, with `adc~ 1`) never fires and is dropped with its `never-fires` warning, as
  before.
- The load cascade reads a message box as Pd's `binbuf_eval` does (`control/soundfiler.rs` `pd_msg_parts`): the
  messages before the first `;` leave its outlet, and after each `;` the first atom names the receiver of the
  messages up to the next one. hvcc's split (`split_msg`) read a box that starts with `;` (I07's
  `[; read-sample ../sound/voice.wav(`) as a local message, so the read never reached `[r read-sample]` and the
  `soundfiler` kept its class refusal. `runtime_feeder` takes the same receivers as the box's senders, so I07's root
  `[../sound/*.aiff|wav( -> [s read-sample]` boxes, which nothing feeds, are no run-time source. A remote message the
  model cannot resolve leaves each read behind its receivers unresolved.

Unit tests: `control/sfhost_sigsub_tests.rs` (the read in `[pd x]` beside an `inlet~` sub-patch and its outlets'
values, the never-firing `tabwrite~` dropped, a live `tabwrite~` of the table and a control `tabwrite` there refused;
a `;` send into `[r]` through `[t a b]` and `[pack s s]`, a second sender nothing feeds, a `metro`-fed sender's
run-time refusal naming it; Pd's split of `,` and `;`). New rows `psf_sigsub` (a read in a sub-patch beside a signal
sub-patch), `psf_sigsub_chain` (I04's shape: the name through `[pd insample]`'s inlet and `[route bang]`, its dead
record inlet) and `psf_semi` (I07's shape), each audible through the signal sub-patch. The `psf_*` probes without
embedding (setup `.10km/evidence/cycle318-worker2-gzmg87zl/psf.sh`, `psf_reread` left out), both pd modes alike
(`psf_branch_{libpd,pdlang}.log` there): `29 rows: 4 audible (4 >= 90 dB), 23 silent on both sides, 2 refused, 0
error; traces 25 line-exact, 2 differ`; the three new rows render at inf dB, line-exact; the old 26 are as step 3b
left them. The base refuses the three (`psf_base_*.log`). A module without a host read is unchanged:
`irdiff_mode.sh` libpd and pdlang over `--sel 'soundfiler|tabread|tabread4|array'` with `--allow-lift`
(`new-rows=3 differing-new=12 lifted=0 moved=0 differing-outside-new=0`) and hvcc on the default rows (`differing=0`,
`differing-outside-new=0`; `irdiff_{libpd,pdlang,hvcc}.log`); `ci/gate.sh fmpd-gate` passes, 0 moved.

The corpus on the host route (`census_i.sh` with this build, `census1/ceni_{libpd,pdlang}.txt`): I04, I05, I06 and
I07 compile in both pd modes (`0 row(s) ... stop: compiles`). Through `harness/plibpd.py` without embedding
(`outcome.sh`, `outcome_branch_{libpd,pdlang}.log`; the copies as section 7, `output~.pd` beside each row, `sound/`
beside the rows): I04L's audible copy `vs1` 126.99 dB (libpd) / 122.95 dB (pdlang), I05L 128.85 / 117.27, I06L (its
two appended connects renumbered) 126.71 / 119.81, the dB of the `-fembed-files` route; I07L (its appended
`[loadbang] -> [level 1(` connects renumbered too: `fix_i07.py`, the copy script counted the root's `#X f` record as a
box) under the default receive rule (plibpd's `<stem>.default-receive` marker, D102) 105.01 / 104.83 dB. Every
trace is line-exact. I07L under `--host-receive-all` (plibpd's default) is refused at `block~` (node 1048600), the
queue's `tabwrite~` coupling of its `window-size` receive (docs/DESIGN-region-control.md, BT5b14): a region
refusal, not a read.

**The next blocker** of the reads is no corpus patch: the four render. An `array` reader (`array size`, `array get`,
...) inside a sub-patch of a patch with a signal sub-patch is built as at the root (`control/prims.rs` `pd_array_specs`
has no nesting test, `DESIGN-control-runtime.md` section 50). Still refused, by name: the list of step 3b (writers and walks of a host-sized table, `array get` with a count of -1,
`tabosc4~` / `tabplay~` over it, a host read inside an abstraction, the render ABI's `-resize`, gate rows).

**Step 5 result** (one receive reached by several load-time reads). A `;` message box that names one `[r]` more than
once (`[; ra m16.wav; rb s16.wav; ra s16.wav(`, the same table read with `-resize` again through one chain) builds
in libpd and pdlang mode; hvcc mode is unchanged. The run-time queue generates its program twice (`build_queue.rs`
`bq_passes`): a flat pass, and a shared pass where each (node, inlet, message) send is generated once as a proc and
called from every place that sends it. The second read reached a send of the chain under a key the first had
already generated (the same file sent twice always does), so the shared pass called that body again: one host load
where the flat pass made two, refused as `the shared run-time queue dispatch program allocated other cells / targets / delays than the
flat one`. Now a proc whose body made a host load (`QSim::pd_host_load_q`, which takes the box's next read) is not
kept under its key (`control/qsim.rs` `send`): the next equal send generates a body of its own, which makes the
read after it, as the flat pass does; the enclosing sends' procs are not kept either, since their bodies made the
load too. Each read is then one of the plan's host loads, in the box's order, and each run of the chain sends its
own load's info list, then its frames.

Unit tests: `control/sfhost_semi_tests.rs` (two reads of table `a` through `[r ra]` with one of `b` between: the
loads' order and files, and both outlets' values per read; three reads; the same file twice is two loads; a `metro`
into a `;` box naming `ra` keeps the run-time refusal, naming the `metro`). New rows `psf_semi_two` (the
`[pd insample]` shape, `tA` played through the signal sub-patch) and `psf_semi_nosig` (a root `[*~ 0.5]` in its
place). The `psf_*` probes without embedding (setup `.10km/evidence/cycle319-worker2-govate53/psf.sh`, `psf_reread`
left out), both pd modes alike (`psf_br_{libpd,pdlang}.log` there): `31 rows: 6 audible (6 >= 90 dB), 23 silent on
both sides, 2 refused, 0 error; traces 27 line-exact, 2 differ`; the two new rows render at inf dB, line-exact
(`5/5 same`); the old 29 are as step 4 left them. A module without a second host read through one send is
unchanged: `irdiff_mode.sh` libpd and pdlang over `--sel 'soundfiler|tabread|tabread4|array'` with `--allow-lift`
(`new-rows=2 differing-new=8 lifted=0 moved=0 differing-outside-new=0`) and hvcc on the default rows (`differing=0`;
`irdiff_sel_{libpd,pdlang}.log`, `irdiff_hvcc.log`); `ci/gate.sh fmpd-gate` and `plibpd-gate` pass, 0 moved.

Still refused, by name: a read into such a receive that a run-time source may send (`SF_HOST_RUNTIME_REFUSAL`,
naming the source), an unfed receive's `soundfiler` (class `soundfiler` is not lowered: no read reaches it), and the
list of step 4.

**Gate rows** (as built). The 32 `psf_*` probes are rows of the compliance test suite, `tests/cases/soundfiler.mk`,
on the host route in libpd and pdlang mode (`make -C tests check`, the `tests` gate leg): 27 rows `exact` and
`trace` (6 audible), `psf_difflen` (B8) and `psf_resize_up` (B18) `trace-except` Pd's one post, and `psf_nosuchtable`
(B6), `psf_usage` (B14) and `psf_reread` (B16) `refused` by name; the suite's oracle writes Pd's posts, the
`verbose(2)` line too, into the golden trace as plibpd's driver does. The embedded route stays covered by the
driver's unit tests.

**Step 3: breadth (about 120).** I04L, I06L (two tables), I07L (a send-fed name) on both routes; the other readers
over a length word (`tabread~`, `tabosc4~`, `tabplay~`, control `tabread`, `array size`); multi-table reads (B7,
B8); `pdlang_host_error` once `3350024b` has landed; the OWL wrapper's code as a patch in the evidence for the
operator; `docs/USER-GUIDE.md` "Sound files". DoD: each patch's outcome row, or its next refusal named.

The scope change for `docs/VANILLA-SCOPE.md` (the Curator's or operator's file): move `soundfiler` out of
"Files" into DEL5's (the vanilla scope deliverable's) lowered scope, as `soundfiler read` in libpd and pdlang
mode, with `write`, `-ascii` and `-raw` staying in "Files". `readsf~` / `writesf~` stay there too: they stream from
disk while DSP runs, which no static host contract above covers.

## 10. Open questions for the operator

- **Q1. The default cap of a host-loaded `-resize` table.** Recommended: the declared size, with `soundfile-cap`
  warning at every such read and `--max-soundfile-frames=<n>` to raise it (section 3). K8 says the declared size is
  what the patch's author fixed. The alternatives are a fixed default (say 2^18 points, 1 MB per table, silent for
  the corpus but large on a 64-table patch) and reading the file's header at compile time when it is found. The
  header option is a hidden dependence on build-host files, close to the implicit embedding the operator ruled out.
- **Q2. One import or two.** Recommended: the one `pdlang_host_load` above, where the host decodes. The
  alternative is a byte-serving import (`pdlang_host_file(ctx, name, &bytes, &n)`) with the decoder inside the
  module. That puts the decoding in one place for every host, but it costs code and flash in every object that reads
  a file, and the OWL would copy a mapped resource through it anyway.
- **Q3. Reads at run time (B16).** Recommended: refused by name for now. No corpus or OWL patch reads after load,
  and a read on the audio thread is a blocking call to the host. If a patch needs it, the same import could be
  allowed from `pdlang_process` with the host's promise that it does not block (OWL resources are mapped, so they
  are fast enough), and the table's cap would bound it.
