/* tests/events.h: a patch's host events, read by tests/host.c and tests/oracle/libpd_render.c.
 *
 * tests/patches/<family>/<patch>.events holds one event per line, either
 *   <frame> float <receive> <value>
 *   <frame> bang <receive>
 * <frame> a multiple of 64, the lines in order of frame (tools/validate.py checks the form). Both
 * renderers send an event before processing the 64-frame block (Pd's tick) that starts at its frame,
 * events of one frame in file order.
 */
#ifndef TESTS_EVENTS_H
#define TESTS_EVENTS_H

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
  long frame;
  int bang;      /* 1: a bang, 0: a float */
  float value;   /* the float's value */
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
    char kind[16], name[256], extra[2];
    long frame;
    float value;
    if (line[0] == '\n') continue;
    if (*n == cap) {
      cap = cap ? 2 * cap : 16;
      ev = realloc(ev, (size_t)cap * sizeof *ev);
      if (!ev) { fprintf(stderr, "events: out of memory\n"); exit(2); }
    }
    test_event *e = &ev[*n];
    if (sscanf(line, "%ld %15s %255s", &frame, kind, name) != 3) goto bad;
    if (strcmp(kind, "bang") == 0) {
      if (sscanf(line, "%*d %*s %*s %1s", extra) == 1) goto bad;
      e->bang = 1;
      e->value = 0;
    } else if (strcmp(kind, "float") == 0) {
      if (sscanf(line, "%*d %*s %*s %f %1s", &value, extra) != 1) goto bad;
      e->bang = 0;
      e->value = value;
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
  fprintf(stderr, "events: %s:%d: not '<frame> float <receive> <value>' or '<frame> bang <receive>' "
          "with frame a multiple of 64, in order: %s", path, lineno, line);
  exit(2);
}

#endif
