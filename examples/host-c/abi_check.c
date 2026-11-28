/*
 * Every host hook of pdlang.h, defined with the signature the header declares.
 *
 * build.sh compiles this file (it does not link it) as C and as C++ with -Wall -Werror, for each target: a
 * definition that no longer matches its declaration in include/pdlang.h is then a compile error here: in C a
 * conflicting type, in C++ a conflicting declaration of a C function (the definitions are in an extern "C" block;
 * outside one, C++ would take a mismatched definition as an overload and only the link would fail). tone.pd calls
 * only pdlang_host_print (main.c defines it); a host defines only the hooks its patch's header lists.
 */
#include "tone.h"

#if PDLANG_CTX_ABI != 1
#error "examples/host-c was written for pdlang ctx ABI 1"
#endif

#ifdef __cplusplus
extern "C" {
#endif

void pdlang_host_print(void *ctx, const char *label, uint32_t ts_samples, const pdlang_atom *atoms,
                       int32_t n) {
  (void)ctx;
  (void)label;
  (void)ts_samples;
  (void)atoms;
  (void)n;
}

void pdlang_host_print_str(void *ctx, uint32_t ts_samples, const char *s) {
  (void)ctx;
  (void)ts_samples;
  (void)s;
}

void pdlang_host_send(void *ctx, uint32_t send_hash, uint32_t ts_samples, const float *atoms,
                      int32_t n) {
  (void)ctx;
  (void)send_hash;
  (void)ts_samples;
  (void)atoms;
  (void)n;
}

int32_t pdlang_host_load(void *ctx, const char *dir, const char *name, uint32_t skip, uint32_t max_frames,
                         int32_t ntables, pdlang_table_buf *tables, pdlang_load_result *result) {
  (void)ctx;
  (void)dir;
  (void)name;
  (void)skip;
  (void)max_frames;
  (void)ntables;
  (void)tables;
  (void)result;
  return 1;
}

#ifdef __cplusplus
}
#endif
