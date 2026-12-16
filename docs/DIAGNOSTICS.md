# Error codes

Every error pdlang prints about a patch ends with its code, a stable name of the rule the patch breaks:

```
pall_tbl.pd:3:14: error: `tabread` (object 1): tables are outside the static loadbang schedule [static-schedule]
```

`-fdiagnostics-format=json` gives the same name as the error's `code`. The message's words may be refined from release to
release; the code stays. Warnings are not listed here: a warning ends with its option (`[-Wnever-fires]`) and is described in
[CLI.md](CLI.md) "Warnings"; a command-line error (`pdlang: error: ...`) has no code. How the diagnostics are printed:
[CLI.md](CLI.md) "Diagnostics".

"The pd modes" below are `-fcompat=libpd` and `-fcompat=pdlang` (the default); "hvcc mode" is `-fcompat=hvcc`. When another
mode builds a refused patch, the first error's `help:` line names it ("Another mode" in CLI.md). A class's status in each mode
is in [OBJECTS.md](OBJECTS.md).

## Reading and checking the patch

| Code | The patch | What to change |
|---|---|---|
| `parse` | A record of the file cannot be read: a field is missing or of the wrong kind. | Fix or delete the record (resave the patch from Pd). |
| `unterminated-record` | A record is cut off: it does not end with `;`. | Add the missing fields and the closing `;`, or delete the record. |
| `unknown-class` | A box names a class neither vanilla Pd nor hvcc has (a typo, or a library that is not loaded), and the box is connected. | Fix the name (the `did you mean` note), pass the folder of the abstraction with `-I`, or remove the box. |
| `unsupported-class` | A box's class is known but pdlang does not compile it (yet). | Replace the box with objects pdlang compiles (OBJECTS.md), or pass the descriptor's folder with `--ext-path` for an external. |
| `class-not-lowered` | A class pdlang does not lower in this mode or in this form (a vanilla class not built yet, a box allowed only unconnected, a class vanilla Pd does not have). | Replace the box, leave it unconnected where the message says that is allowed, or try another mode. |
| `outside-scope` | A class outside pdlang's scope: it needs the file system, the editor, sockets, wall-clock time or the canvas (docs/VANILLA-SCOPE.md "Excluded"), or is an external deferred until the core objects are built. | Remove the box; a compiled patch cannot use it. |
| `ext-descriptor` | An `--ext-path` directory that does not exist, or an external's descriptor (`<class>.desc`) with a key that is missing or wrong. | Fix the path, or the key the message names in the descriptor file. |
| `hvcc-unknown-class` | hvcc mode: a class hvcc does not know, which hvcc refuses too. | Build in a pd mode, or replace the box with one hvcc knows. |
| `hvcc-ir-object` | hvcc mode: a `pd @hv_obj` box, an object of hvcc's internal IR, not of a Pd patch. libpd and pdlang mode compile one whose canvas holds a box as the sub-patch Pd makes of it (the `hv-obj-subpatch` warning) and refuse one holding no box, nothing or comments only (`class-not-lowered`). | Use the Pd object it stands for (only `log2` / `log10` are taken), or build in a pd mode a box whose canvas holds the boxes it computes with (heavylib's abstractions). |
| `old-dial` | Vanilla Pd's old dial (`hdl` / `vdl`), a radio that sends (index, 1) lists where `hradio` / `vradio` send a float. | Use `hradio` / `vradio`. |
| `bad-connection` | A connection into an inlet or from an outlet the box does not have, or a box connected to itself. | Delete the connection or connect another inlet. |
| `signal-into-control` | A signal outlet is connected to an inlet that takes messages, or control reads a signal where the mode does not lower it. | Convert the signal with `snapshot~` or `env~` first, or remove the connection. |
| `toplevel-lets` | An `inlet~` / `outlet~` on the top-level patch, which no parent patch feeds or reads. | Use `adc~` / `dac~` on the top level. |
| `no-output` | The patch's `dac~` objects have no connected inlet and nothing else of the patch reaches the host (no print, host send or MIDI): it makes no sound. A patch with no `dac~` at all compiles and renders silence, as Pd runs it, unless something else refuses it (that refusal names its box). | Connect the signal to a `dac~`. |
| `io-channel` | A `dac~` / `adc~` channel outside the channels pdlang builds, a channel argument that is not an integer (hvcc mode), or a multichannel `adc~ -m`. | Use `dac~` channels 1 and 2 (`adc~` 1 to 64), as integers in hvcc mode. |

## Arguments and messages

| Code | The patch | What to change |
|---|---|---|
| `bad-argument` | A creation argument the box does not take: not a number where one is needed, too many or too few, a cast or a label the mode refuses, an empty expression. | Give the box the arguments the message names. |
| `no-table-name` | A table, delay-line or text object with no name (or more than one), so it reads or writes nothing. | Give the box the name of its table, delay line or text. |
| `no-method` | A message the box has no method for (vanilla Pd posts "no method" or an inlet error and does nothing). | Send the box a message it takes, or remove the connection. |
| `external-method` | A message into a signal external's box that the compiled patch does not build as Pd runs it: one that is not a float into a signal inlet past the first, or a float into the main signal inlet beside a signal connection or from a message box that also calls a method. | Send methods to the main inlet and floats from a box of their own. |
| `symbol-value` | A symbol where the mode stores or computes a number (hvcc mode keeps a symbol's hash), or a symbol into a number inlet. | Send numbers, or build in a pd mode where the message allows it. |
| `runtime-symbol` | A symbol or selector made at run time, which the compiled patch cannot name in advance. | Use a symbol written in the patch. |
| `list-function` | A `list` box with a function or arguments the mode does not build as Pd does (an unknown function, arguments after the function, a case Pd does not accept). | Write the function Pd's way, with its arguments into the right inlet. |
| `time-unit` | A tempo or time unit other than one millisecond (a creation argument or a `tempo` message). | Use milliseconds, or scale the times in the patch. |
| `host-parameter` | A host parameter or event declaration hvcc refuses (two names that differ only in case, a bad name, conflicting ranges), or a message into an extern send that is not floats or a bang. | Rename or fix the declaration, or send floats. |
| `send-receive` | A send or receive form the mode does not lower: more than one argument, a numeric name, a connection into its name inlet, a remote message the mode cannot wire, a GUI with a send or receive name. | Write the form the message names (the `help:` line gives the edit where there is one). |

## Signal objects

| Code | The patch | What to change |
|---|---|---|
| `message-into-signal` | A message into an inlet of a signal object that takes only signals in this form, or a run-time change of a parameter the mode builds as a constant. | Drive the inlet with a signal (`sig~`, `line~`), or set the value as a creation argument. |
| `mixed-inlet` | One inlet of a signal operator gets both a signal and a message, or a creation argument and a signal into the right inlet. | Use one kind of input per inlet (drop the argument, or convert the message with `sig~`). |
| `undriven-signal-edge` | hvcc mode: a control box into a signal object's inlet that the run-time queue does not drive. | Put a `sig~` between the control box and the signal object (the `help:` line names it). |
| `delay-line` | A `delwrite~` with no reader, a reader with no writer, a delay time that is not a positive number, two writers of one name, a reader longer than its line, or a delay line in a shape pdlang does not order. | Pair every `delread~` / `vd~` with one `delwrite~` of its name and a valid time. |
| `signal-bus` | A `s~` / `r~` / `throw~` / `catch~` with no name, more than one name, or no partner of its name. | Name each bus and give it a sender and a receiver. |
| `runtime-value` | An object whose output is a run-time signal value (or event) wired anywhere but where pdlang reads it. | Connect it only as the message says. |
| `reblock` | A `block~` / `switch~` that reblocks its canvas (another block size, overlap or resampling). | Remove the `block~` or keep the 64-sample block. |
| `hvcc-port` | hvcc mode: a connection into an inlet or from an outlet that hvcc's version of the object does not have. | Connect only the inlets hvcc's object has, or build in a pd mode. |
| `hvcc-graph` | hvcc mode: a signal graph whose result depends on how hvcc reorders or prunes it, which pdlang does not reproduce (unconnected inlets of an abstraction, fan-ins whose order hvcc picks, objects hvcc deletes). | Connect every inlet, or build in a pd mode. |
| `hvcc-undefined` | hvcc mode: hvcc's C has undefined or target-dependent behaviour there (a NaN result, a division or shift out of range, a read past a list's end). | Change the values so the operation is defined, or build in a pd mode. |

## Tables and files

| Code | The patch | What to change |
|---|---|---|
| `table-access` | A table read or written in a way the mode does not lower: a second writer, a writer at run time, no table of that name, a bang that outputs a pointer, a table re-targeted at run time. | Keep one writer per table, name a table of the patch, and set the table at load. |
| `garray-method` | A message to a table that runs one of Pd's array methods at message time (`sinesum`, `cosinesum`, `resize`, `read`, ...), a `normalize` whose factor is not one constant float, or a load-time `sinesum` / `cosinesum` whose size is no power of two (Pd rounds it and posts "rounding to M points"). | Fill the table at load with a list, `const` or a power-of-two `sinesum`, give `normalize` a constant factor, or compute the waveform in the patch. |
| `soundfiler` | A `soundfiler` read pdlang does not embed: at run time, inside an abstraction, or a `write`. | Read the file from the load cascade with `--embed-file`, in the root patch. |

## Control

| Code | The patch | What to change |
|---|---|---|
| `static-schedule` | The patch builds on the static loadbang schedule (no run-time queue), and a box needs run-time input, timing, a table or a value the schedule does not model. In the pd modes a box refused for its class alone is built on the run-time queue instead (the `queue-fallback` warning, CLI.md "Warnings"): this error stays where the queue handles a message otherwise than Pd (a list into `select` or `moses`, a list into `spigot`'s right inlet, ...; a message `sig~` has no method for is built, the warning naming Pd's post), where the queue refuses the patch too (its cause follows), or under `-Werror=queue-fallback`. | Usually another mode builds it (the `help:` line); otherwise connect the box so it runs at load only. |
| `control-target` | A box of a class that cannot receive messages on the static schedule. | Remove the connection into it, or build in a mode whose queue lowers it. |
| `control-source` | A box of a class that cannot send messages on the static schedule. | Start the chain from a `loadbang`, a message box, `t`, `del` or `bng`. |
| `queue-class` | A box of a class the run-time control queue does not lower. | Remove the box, or replace it with objects the queue lowers (OBJECTS.md). |
| `message-loop` | A synchronous message loop the compiler cannot bound: a chain nested more than 256 boxes deep, a recursion, or a feedback path (the box the loop re-enters, and the box that sends the message back into it); a counted loop whose body sends into a `pipe`, `delay` or `metro` whose pending messages it cannot bound; a bang into an `until` that nothing in the patch stops. | Break the loop with a `del 0`, or bound it with a counter the compiler can see; send an `until` a count, or connect a stop to its right inlet. |

## The driver

| Code | The compile | What to change |
|---|---|---|
| `error-limit` | `-ferror-limit=` errors were printed and there was one more (`fatal error`, not counted). | Fix the errors shown, or raise the limit (`-ferror-limit=0`: none). |
| `write` | An output file could not be written. | Check the directory and its permissions. |
| `emit` | An output could not be made: its directory does not exist, two outputs (`-o`, `-emit-header=`, `-MF`) have one name, or the object could not be emitted for the target. | Name an existing directory and a file of its own for each output; anything else is a compiler bug to report. |
| `internal` | The generated code failed verification. | Report it: this is a compiler bug. |
| `refused` | Any other refusal: no code above names its rule yet. | Read the message: it names the box and what is refused. |
