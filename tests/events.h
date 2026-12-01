/* tests/events.h: a patch's host events, read by tests/host.c, tests/oracle/libpd_render.c and
 * tests/oracle/hvcc_render.c.
 *
 * tests/patches/<family>/<patch>.events holds one event per line, one of
 *   <frame>[+<delay ms>] float <receive> <value>
 *   <frame>[+<delay ms>] bang <receive>
 *   <frame>[+<delay ms>] list <receive> <value> [<value> ...]
 * <frame> a multiple of 64, the lines in order of frame (tools/validate.py checks the form). Every renderer sends
 * an event before processing the 64-frame block (Pd's tick) that starts at its frame (with a host block of N frames,
 * tests/host.c --block N and tests/oracle/libpd_render.c --host-block N: before the first host block that starts at
 * or after its frame), events of one frame in file order. A list holds 1 to TEST_EVENT_MAX floats; its <receive> is a name or an hvcc receiver hash, `0x` and up to
 * eight hex digits (hvcc's hv_string_to_hash of the name: `0x67e37ca3` is `__hv_notein`); the bang and float forms
 * take a name only. The optional `+<delay ms>` of any form is the delay argument of hvcc's hv_sendMessageToReceiver
 * and pdlang_send_message: the message's time is the block's start plus that delay, truncated to a sample (a
 * sub-tick time, which the frame alone cannot give).
 */
#ifndef TESTS_EVENTS_H
#define TESTS_EVENTS_H

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define TEST_EVENT_MAX 16

typedef struct {
  long frame;
  int kind;        /* 0 bang, 1 float, 2 list */
  int n;           /* the values: 0 for a bang, 1 for a float, 1..TEST_EVENT_MAX for a list */
  float value[TEST_EVENT_MAX];
  double delay_ms; /* the event's delay, else 0 */
  int by_hash;     /* 1: a list to an hvcc receiver hash (`hash`), not a name */
  uint32_t hash;
  char name[256];
} test_event;

/* Reads path into a malloc'd array, *n its length; NULL path: no events. Exits 2 on a malformed line. */
static test_event *test_events_read(const char *path, int *n) {
  *n = 0;
  if (!path) return NULL;
  FILE *f = fopen(path, "r");
  if (!f) { fprintf(stderr, "events: cannot open %s\n", path); exit(2); }
  test_event *ev = NULL;
  int cap = 0, lineno = 0;
  char line[1024];
  while (fgets(line, sizeof line, f)) {
    lineno++;
    char at[64], kind[16], name[256], extra[2];
    int pos = 0;
    float value;
    if (line[0] == '\n') continue;
    if (*n == cap) {
      cap = cap ? 2 * cap : 16;
      ev = realloc(ev, (size_t)cap * sizeof *ev);
      if (!ev) { fprintf(stderr, "events: out of memory\n"); exit(2); }
    }
    test_event *e = &ev[*n];
    memset(e, 0, sizeof *e);
    if (sscanf(line, "%63s %15s %255s%n", at, kind, name, &pos) != 3) goto bad;
    char *end;
    long frame = strtol(at, &end, 10);
    if (end == at) goto bad;
    if (*end == '+') {
      char *dend;
      e->delay_ms = strtod(end + 1, &dend);
      if (dend == end + 1 || *dend || !(e->delay_ms >= 0)) goto bad;
    } else if (*end) {
      goto bad;
    }
    if (strcmp(kind, "bang") == 0) {
      if (sscanf(line, "%*s %*s %*s %1s", extra) == 1) goto bad;
      e->kind = 0;
    } else if (strcmp(kind, "float") == 0) {
      if (sscanf(line, "%*s %*s %*s %f %1s", &value, extra) != 1) goto bad;
      e->kind = 1;
      e->n = 1;
      e->value[0] = value;
    } else if (strcmp(kind, "list") == 0) {
      const char *p = line + pos;
      int used;
      e->kind = 2;
      while (sscanf(p, "%f%n", &value, &used) == 1) {
        if (e->n == TEST_EVENT_MAX) goto bad;
        e->value[e->n++] = value;
        p += used;
      }
      if (e->n == 0 || sscanf(p, "%1s", extra) == 1) goto bad;
      if (name[0] == '0' && name[1] == 'x') {
        char *hend;
        unsigned long h = strtoul(name + 2, &hend, 16);
        if (hend == name + 2 || *hend || hend - (name + 2) > 8) goto bad;
        e->by_hash = 1;
        e->hash = (uint32_t)h;
      }
    } else {
      goto bad;
    }
    if (frame < 0 || frame % 64 != 0 || (*n && frame < ev[*n - 1].frame)) goto bad;
    e->frame = frame;
    snprintf(e->name, sizeof e->name, "%s", name);
    (*n)++;
  }
  fclose(f);
  return ev;
bad:
  fprintf(stderr, "events: %s:%d: not '<frame>[+<delay ms>] float <receive> <value>', '<frame>[+<delay ms>] bang "
          "<receive>' or '<frame>[+<delay ms>] list <receive | 0xHASH> <value>...' with frame a multiple of 64, in "
          "order: %s",
          path, lineno, line);
  exit(2);
}

#endif
