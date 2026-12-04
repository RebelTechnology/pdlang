/* tests/oracle/libpd_midi.c: the MIDI-output oracle: renders a patch with vanilla Pd (libpd) as libpd_render.c does
 * and writes each MIDI message Pd's output objects (noteout, ctlout, bendout, pgmout, touchout, polytouchout,
 * midiout) send as the trace line tests/host.c --sends prints for pdlang's host send of the same message.
 *
 * Usage: as libpd_render.c, which this file includes unchanged (its main renamed): <exe> [--host-block N [--in]]
 *        [--sends <name>[,<name>...]] <patch.pd> <out.f32> <out.trace> <sample rate> <frames> [<patch.events>]
 *
 * Pd's MIDI output path: each class's float method (src/x_midi.c:586-837 at f009fd8d) calls outmidi_<kind>(port,
 * channel, ...), the 1-based channel argument (or inlet) less 1, clipped at 0, split into port (binchan >> 4) and
 * channel (binchan & 15); the values truncated by (int), pgmout's value less 1 and clipped to 0..127, bendout's value
 * plus 8192; midiout's port its argument less 1 (0 below 1), one outmidi_byte per float of a float or a list. libpd's
 * outmidi_* (src/s_libpdmidi.c:9-58 at f009fd8d, the file libpd 0.16.1 builds into libpd.a) call the hook of the
 * kind with the channel (port << 4) | channel, each value clipped (7 bits; a pitch bend to 0..16383, then less 8192;
 * a byte to 8 bits, its port to 12). Each hook here prints one line at once, at Pd's logical time, so it falls among
 * the tick's console lines where Pd sends it, as libpd_render.c prints a --sends message.
 *
 * The line is "<ms>\tsend 0x<hash>: <values>" (%08x, %d), the hash hvcc's of the send hvcc's abstraction of the class
 * ends in (pdlang's pd modes lower the classes through them: crates/pdlang-control/src/control/libs.rs LIB_NOTEOUT
 * ...; docs/STATE-ABI.md, the MIDI sends), the values in that abstraction's [pack] order:
 *   noteon         __hv_noteout       pitch velocity channel
 *   controlchange  __hv_ctlout        value controller channel
 *   polyaftertouch __hv_polytouchout  value pitch channel
 *   programchange  __hv_pgmout        program channel           (Pd's 0-based program, the abstraction's [- 1])
 *   aftertouch     __hv_touchout      value channel
 *   pitchbend      __hv_bendout       value+8192 channel        (the abstraction's [+ 8192])
 *   midibyte       __hv_midiout       byte
 * The channel is the hook's, 0-based with the port in its high bits, as the abstraction's [- 1] -> [max] gives it.
 * A midibyte line has no port: the abstraction sends the port on its own (__hv_midioutport, at load and on each port
 * inlet float), a call Pd's output path has no counterpart for. For integer values in MIDI's ranges each line is the
 * one pdlang's host send prints; the abstractions neither truncate nor clip, so another value differs.
 */
#define main libpd_render_main
#include "libpd_render.c"
#undef main

static void midi_noteon(int channel, int pitch, int velocity) {
  send_head("__hv_noteout");
  fprintf(g_trace, " %d %d %d\n", pitch, velocity, channel);
}

static void midi_controlchange(int channel, int controller, int value) {
  send_head("__hv_ctlout");
  fprintf(g_trace, " %d %d %d\n", value, controller, channel);
}

static void midi_polyaftertouch(int channel, int pitch, int value) {
  send_head("__hv_polytouchout");
  fprintf(g_trace, " %d %d %d\n", value, pitch, channel);
}

static void midi_programchange(int channel, int value) {
  send_head("__hv_pgmout");
  fprintf(g_trace, " %d %d\n", value, channel);
}

static void midi_aftertouch(int channel, int value) {
  send_head("__hv_touchout");
  fprintf(g_trace, " %d %d\n", value, channel);
}

static void midi_pitchbend(int channel, int value) {
  send_head("__hv_bendout");
  fprintf(g_trace, " %d %d\n", value + 8192, channel);
}

static void midi_byte(int port, int byte) {
  (void)port;
  send_head("__hv_midiout");
  fprintf(g_trace, " %d\n", byte);
}

int main(int argc, char **argv) {
  /* libpd keeps one instance's hooks, set before libpd_init as libpd_render.c sets its print hook. */
  libpd_set_noteonhook(midi_noteon);
  libpd_set_controlchangehook(midi_controlchange);
  libpd_set_polyaftertouchhook(midi_polyaftertouch);
  libpd_set_programchangehook(midi_programchange);
  libpd_set_aftertouchhook(midi_aftertouch);
  libpd_set_pitchbendhook(midi_pitchbend);
  libpd_set_midibytehook(midi_byte);
  return libpd_render_main(argc, argv);
}
