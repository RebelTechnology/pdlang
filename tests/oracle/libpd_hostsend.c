/* tests/oracle/libpd_hostsend.c: the host-send oracle: renders the golden/libpd/ golden of a HOST_SEND patch
 * (tests/rules.mk) as libpd_render.c does, with the --sends names also bound while the patch loads, so each message
 * the patch sends to one of them at load (a loadbang into `[s x]` or into `[; x 1(`) is a trace line, at 0.000, as
 * pdlang's host gets it.
 *
 * Usage: as libpd_render.c, which this file includes unchanged: <exe> [--host-block N [--in]] [--sends <names>]
 *        <patch.pd> <out.f32> <out.trace> <sample rate> <frames> [<patch.events>]
 *
 * libpd_render.c binds the names after libpd_openfile, so that its receiver, bound last, heads each name's bind list
 * (pd_bind puts a new binding first) and gets each run-time message before the patch's receives. The wrapper the name
 * libpd_openfile stands for in libpd_render.c (its one call) sets the send hooks and binds each name before the patch
 * opens, and unbinds them once it is open, so libpd_render.c's own binds head the lists again (a name bound twice
 * would trace each run-time message twice). While the patch loads, its receives are bound after the wrapper's, so a
 * load-time message to a name a receive of the patch also binds reaches that receive before the host.
 */
#include "z_libpd.h"

static void *oracle_hostsend_openfile(const char *base, const char *dir);

#define libpd_openfile oracle_hostsend_openfile
#include "libpd_render.c"
#undef libpd_openfile

static void *oracle_hostsend_openfile(const char *base, const char *dir) {
  void *bound[MAX_SENDS];
  if (g_nsend) {
    libpd_set_banghook(send_bang);
    libpd_set_floathook(send_float);
    libpd_set_symbolhook(send_symbol);
    libpd_set_listhook(send_list);
    libpd_set_messagehook(send_message);
  }
  for (int i = 0; i < g_nsend; i++) bound[i] = libpd_bind(g_sendname[i]);
  void *patch = libpd_openfile(base, dir);
  for (int i = 0; i < g_nsend; i++) libpd_unbind(bound[i]);
  return patch;
}
