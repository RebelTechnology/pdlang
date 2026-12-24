/* tests/oracle/hvcc_wasm_stdio.h: the file glue of hvcc_render.c's emcc build (hvcc_render.sh with
 * HVCC_TARGET=wasm32), forced in with `-include` on that one source; hvcc's own C is compiled without it.
 *
 * emscripten's STANDALONE_WASM libc has no open(): fopen returns NULL whatever wasmtime preopens
 * (tests/tools/emcc_oracle.py measured it). So the renderer's files are the standard streams instead, which
 * hvcc_render.sh redirects: the first file opened for writing (the audio, argv[1]) is stdout, the second
 * (the trace, argv[2]) is stderr, and a file opened for reading (the host events) is stdin. fclose flushes.
 * hvcc_render.c's own error messages then reach the trace file; they come only with a non-zero exit, on
 * which hvcc_render.sh prints that file and removes the outputs.
 */
#include <stdio.h>

static FILE *hvcc_wasm_fopen(const char *path, const char *mode) {
  static int writes;
  (void)path;
  if (mode[0] == 'r') return stdin;
  return writes++ == 0 ? stdout : stderr;
}

#define fopen hvcc_wasm_fopen
#define fclose fflush
