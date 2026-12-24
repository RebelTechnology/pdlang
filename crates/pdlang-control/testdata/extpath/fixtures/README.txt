Descriptors the compiler's unit tests load with `--ext-path` (ExtClass::load_ext_path) to exercise the C-external
lowering without a class of a real library: the compiler embeds only Pd's own extra/ classes (bob~, choice, loop~, lrshift~).

Each file describes a class named `pfx<shape>` with the let shapes, methods, creation types, inlet scalars, clocks and
sends of a class the lowering builds (a signal unit, a mixed unit with or without a clock, a control class with
forwarding inlets, float inlets, list outlets of one and two atoms, a list method; `pfxlsig~` a signal unit whose
main inlet is a `signal` method beside a list method; `pfxpak` a `variadic table` class of proxy inlets whose third
row has other lets; `pfxmulti~` a signal unit with a clock whose `multiout` line, ELSE's `ffdelay~`'s, makes two
float creation arguments or a two-atom `time` multichannel while no signal reaches its inlet 1; `pfxshape~` a signal
unit shaped as ELSE's `xfade~`, whose `letvalues` line keeps its lines' lets below 2 and whose `letshapes` rows give
its lets, inlet scalar and heap from 2 to below 4 and at 4; `pfxgroups` a control class shaped as ELSE's `unmerge`,
whose `letshapes` rows give it more outlets from 3 and whose `listsends` line, `list=groups:1:1`, sends a list in
groups of its creation atom 1 or the float of its inlet 1). No C source defines them: the tests
read the IR, the queue plan and the header, and never link or run the object. The `pfx` prefix keeps them apart from
every other test's class: the loaded registry is the process's.

A test needing another shape adds a file here under a new `pfx` name, never by editing a shape another test reads.
