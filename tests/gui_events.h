/* tests/gui_events.h: a `-fhost-gui` patch's user actions on its boxes, read by tests/host.c (a HOST_GUI build) and
 * tests/oracle/libpd_gui.c (docs/DESIGN-host-gui.md section 5).
 *
 * tests/patches/<family>/<patch>.gui holds one event per line, one of
 *   <frame>[+<delay ms>] gui <id> [<atom> ...]
 *   <frame>[+<delay ms>] click <id>
 * <id> a box's id path (`12`, `7/3`: docs/DESIGN-host-gui.md section 2), <frame> a multiple of 64, the lines in order
 * of frame (tools/validate.py checks the form). A `gui` event is the box's user action, pdlang_gui_input with 0 to
 * TEST_EVENT_MAX typed atoms, each `f:<value>` (a float) or `s:<symbol>` (a symbol of 1 to TEST_EVENT_SYM - 1 bytes,
 * no space): none for a click on a bng or a tgl, one float for a value box, one symbol for a symbolatom, any atoms for
 * a listbox. A `click` event is pdlang_box_click on a message box. Every renderer performs an event before the
 * 64-frame block that starts at its frame, after the block's tests/events.h events, the events of one frame in file
 * order. The optional `+<delay ms>` is the call's delay argument; the libpd oracle refuses it (Pd acts at the tick).
 *
 * An <id> written `!<id>` (or `!#<index>`, a table index, any integer) is an event the host expects refused:
 * tests/host.c makes the call and fails the render unless the module answers 0, and the oracle does nothing for it.
 */
#ifndef TESTS_GUI_EVENTS_H
#define TESTS_GUI_EVENTS_H

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "events.h" /* TEST_EVENT_MAX, TEST_EVENT_SYM, TEST_ATOM_* */

#define GUI_ID_MAX 64

typedef struct {
  long frame;
  double delay_ms; /* the event's delay, else 0 */
  int click;       /* 1: a `click` event (pdlang_box_click), 0: a `gui` event (pdlang_gui_input) */
  int n;           /* a gui event's atoms, 0..TEST_EVENT_MAX */
  int type[TEST_EVENT_MAX];  /* atom i's type: TEST_ATOM_FLOAT or TEST_ATOM_SYMBOL */
  float value[TEST_EVENT_MAX];
  char sym[TEST_EVENT_MAX][TEST_EVENT_SYM];
  int refused;     /* 1: a `!` event, which the host expects refused */
  int by_index;    /* 1: a `!#<index>` event (`index`), not an id */
  long index;
  char id[GUI_ID_MAX]; /* the id path, without the `!` */
} gui_event;

/* 1 when s is an id path: decimal indices joined by `/`. */
static int gui_id_ok(const char *s) {
  int digits = 0;
  for (; *s; s++) {
    if (*s >= '0' && *s <= '9') {
      digits++;
    } else if (*s == '/' && digits) {
      digits = 0;
    } else {
      return 0;
    }
  }
  return digits > 0;
}

/* Reads atom token t (`f:<value>`, `s:<symbol>`) into atom i of e; 0 when t is none. */
static int gui_event_atom(gui_event *e, int i, const char *t) {
  if (t[0] == 'f' && t[1] == ':') {
    char *end;
    e->type[i] = TEST_ATOM_FLOAT;
    e->value[i] = strtof(t + 2, &end);
    return end != t + 2 && *end == '\0' && e->value[i] == e->value[i];
  }
  if (t[0] == 's' && t[1] == ':' && t[2] && strlen(t + 2) < TEST_EVENT_SYM) {
    e->type[i] = TEST_ATOM_SYMBOL;
    snprintf(e->sym[i], TEST_EVENT_SYM, "%s", t + 2);
    return 1;
  }
  return 0;
}

/* Reads path into a malloc'd array, *n its length; NULL path: no events. Exits 2 on a malformed line. */
static gui_event *gui_events_read(const char *path, int *n) {
  *n = 0;
  if (!path) return NULL;
  FILE *f = fopen(path, "r");
  if (!f) { fprintf(stderr, "gui events: cannot open %s\n", path); exit(2); }
  gui_event *ev = NULL;
  int cap = 0, lineno = 0;
  char line[1024];
  while (fgets(line, sizeof line, f)) {
    lineno++;
    char at[64], kind[16], id[GUI_ID_MAX + 2], tok[TEST_EVENT_SYM + 2];
    int pos = 0, used;
    if (line[0] == '\n') continue;
    if (*n == cap) {
      cap = cap ? 2 * cap : 16;
      ev = realloc(ev, (size_t)cap * sizeof *ev);
      if (!ev) { fprintf(stderr, "gui events: out of memory\n"); exit(2); }
    }
    gui_event *e = &ev[*n];
    memset(e, 0, sizeof *e);
    if (sscanf(line, "%63s %15s %65s%n", at, kind, id, &pos) != 3) goto bad;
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
    if (frame < 0 || frame % 64 != 0 || (*n && frame < ev[*n - 1].frame)) goto bad;
    e->frame = frame;
    if (strcmp(kind, "click") == 0) {
      e->click = 1;
    } else if (strcmp(kind, "gui") != 0) {
      goto bad;
    }
    const char *p = line + pos;
    while (sscanf(p, "%129s%n", tok, &used) == 1) {
      /* A token longer than tok is cut, the rest left in p: a malformed line, not two atoms. */
      if (e->click || (p[used] && p[used] != ' ' && p[used] != '\t' && p[used] != '\n')) goto bad;
      if (e->n == TEST_EVENT_MAX || !gui_event_atom(e, e->n, tok)) goto bad;
      e->n++;
      p += used;
    }
    const char *target = id;
    if (id[0] == '!') {
      e->refused = 1;
      target = id + 1;
      if (target[0] == '#') {
        char *iend;
        e->index = strtol(target + 1, &iend, 10);
        if (iend == target + 1 || *iend) goto bad;
        e->by_index = 1;
      }
    }
    if (!e->by_index && !gui_id_ok(target)) goto bad;
    if (strlen(target) >= GUI_ID_MAX) goto bad;
    snprintf(e->id, sizeof e->id, "%s", target);
    (*n)++;
  }
  fclose(f);
  return ev;
bad:
  fprintf(stderr, "gui events: %s:%d: not '<frame>[+<delay ms>] gui <id> [<f:value | s:symbol>...]' or "
          "'<frame>[+<delay ms>] click <id>' (an id `12` or `7/3`, `!` before it for an expected refusal, `!#<index>`) "
          "with frame a multiple of 64, in order: %s", path, lineno, line);
  exit(2);
}

#endif
