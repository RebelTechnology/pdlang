/* tests/oracle/libpd_c.c: the linked-C oracle: renders a patch with vanilla Pd (libpd) as libpd_render.c does, with C
 * that libpd does not carry (an externals library's classes) compiled and linked into the binary, so the patch can
 * create its classes. tests/rules.mk builds one binary per ORACLE_C patch (its argument `<setup>=<source.c> ...`,
 * tests/README.md "Running another repository's rows") and renders that patch's golden/libpd-c/ golden with it.
 *
 * Usage: as libpd_render.c, which this file includes unchanged: <exe> [--host-block N [--in]] [--sends <names>]
 *        <patch.pd> <out.f32> <out.trace> <sample rate> <frames> [<patch.events>]
 *
 * ORACLE_C_SETUPS (-D, rules.mk) is the list `X(a_setup) X(b_setup)` of the linked sources' setup functions. Each is
 * called right after libpd_init(), before the patch opens, as Pd calls an external's setup when it loads its library:
 * the call is made by a wrapper the name libpd_init stands for in libpd_render.c (its one call), so libpd_render.c's
 * start-up print hook, which drops every line, is still set: a console post a setup makes (a deprecation notice) is no
 * part of the patch's trace, as pdlang's build runs no setup.
 */
#include "z_libpd.h"

#ifndef ORACLE_C_SETUPS
#error "ORACLE_C_SETUPS: build with -DORACLE_C_SETUPS='X(<setup>) ...' (tests/rules.mk)"
#endif

#define X(f) void f(void);
ORACLE_C_SETUPS
#undef X

static int oracle_c_init(void) {
  int rc = libpd_init();
#define X(f) f();
  ORACLE_C_SETUPS
#undef X
  return rc;
}

#define libpd_init oracle_c_init
#include "libpd_render.c"
#undef libpd_init
