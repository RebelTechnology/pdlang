/* tests/events.h: a patch's host events, read by tests/host.c, tests/oracle/libpd_render.c and
 * tests/oracle/hvcc_render.c.
 *
 * tests/patches/<family>/<patch>.events holds one event per line, one of
 *   <frame>[+<delay ms>] float <receive> <value>
 *   <frame>[+<delay ms>] bang <receive>
 *   <frame>[+<delay ms>] list <receive> <value> [<value> ...]
 *   <frame>[+<delay ms>] msg <receive> <atom> [<atom> ...]
 * <frame> a multiple of 64, the lines in order of frame (tools/validate.py checks the form). Every renderer sends
 * an event before processing the 64-frame block (Pd's tick) that starts at its frame (with a host block of N frames,
 * tests/host.c --block N and tests/oracle/libpd_render.c --host-block N: before the first host block that starts at
 * or after its frame), events of one frame in file order. A list holds 1 to TEST_EVENT_MAX floats; its <receive> is a name or an hvcc receiver hash, `0x` and up to
 * eight hex digits (hvcc's hv_string_to_hash of the name: `0x67e37ca3` is `__hv_notein`); the bang and float forms
 * take a name only. The optional `+<delay ms>` of any form is the delay argument of hvcc's hv_sendMessageToReceiver
 * and pdlang_send_message: the message's time is the block's start plus that delay, truncated to a sample (a
 * sub-tick time, which the frame alone cannot give).
 *
 * A msg event is a typed atom list, the atoms a host passes to one host-ABI-2 send (docs/DESIGN-host-abi.md section
 * 2): 1 to TEST_EVENT_MAX atoms, each `f:<value>` (a float), `s:<symbol>` (a symbol of 1 to TEST_EVENT_SYM - 1
 * bytes, no space) or `b` (a bang), its <receive> a name or an hvcc receiver hash as a list's. What the atoms mean is
 * the mode's: in Pd a leading symbol is the selector (`msg r s:set f:3` is the message `set 3`, `msg r s:symbol
 * s:foo` the symbol `foo`), otherwise one bang, one float or a list; in hvcc atom i is the message's element i and
 * there is no selector. Each renderer says how it sends one.
 *
 * A <receive> written `!<target>` is an event the host expects refused: tests/host.c makes the call and fails the
 * render unless the module answers 0, and the oracles send nothing for it (the refused call reaches no receive, so
 * the golden is the trace without it). <target> is `#<index>`, a pdlang_param_info index (any integer: one out of
 * range is refused), or a name, the descriptor entry of that name whatever its type (an output entry's index is
 * refused).
 */
#ifndef TESTS_EVENTS_H
#define TESTS_EVENTS_H

#include <ctype.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define TEST_EVENT_MAX 16
#define TEST_EVENT_SYM 128

/* A msg atom's type, as the host ABI's pdlang_atom numbers them. */
enum { TEST_ATOM_BANG = 0, TEST_ATOM_FLOAT = 1, TEST_ATOM_SYMBOL = 2 };

typedef struct {
  long frame;
  int kind;        /* 0 bang, 1 float, 2 list, 3 msg */
  int n;           /* the values: 0 for a bang, 1 for a float, 1..TEST_EVENT_MAX for a list or a msg's atoms */
  float value[TEST_EVENT_MAX];         /* a msg: atom i's float when type[i] is TEST_ATOM_FLOAT */
  int type[TEST_EVENT_MAX];            /* a msg: atom i's type (TEST_ATOM_*) */
  char sym[TEST_EVENT_MAX][TEST_EVENT_SYM]; /* a msg: atom i's symbol when type[i] is TEST_ATOM_SYMBOL */
  double delay_ms; /* the event's delay, else 0 */
  int by_hash;     /* 1: a list or msg to an hvcc receiver hash (`hash`), not a name */
  uint32_t hash;
  int refused;     /* 1: a `!<target>` event, which the host expects refused (`name` is the target without the `!`) */
  int by_index;    /* 1: a `!#<index>` event (`index`), not a name */
  long index;
  char name[256];
} test_event;

/* 1 when every atom of msg event e is a float (0 for any other event). */
static inline int test_event_floats_only(const test_event *e) {
  if (e->kind != 3) return 0;
  for (int i = 0; i < e->n; i++)
    if (e->type[i] != TEST_ATOM_FLOAT) return 0;
  return 1;
}

/* Reads one msg atom (`f:<value>`, `s:<symbol>`, `b`) from token t into atom i of e; 0 when t is none. */
static int test_event_atom(test_event *e, int i, const char *t) {
  if (strcmp(t, "b") == 0) {
    e->type[i] = TEST_ATOM_BANG;
    return 1;
  }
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
    } else if (strcmp(kind, "list") == 0 || strcmp(kind, "msg") == 0) {
      const char *p = line + pos;
      int used;
      if (kind[0] == 'l') {
        e->kind = 2;
        while (sscanf(p, "%f%n", &value, &used) == 1) {
          if (e->n == TEST_EVENT_MAX) goto bad;
          e->value[e->n++] = value;
          p += used;
        }
      } else {
        char tok[TEST_EVENT_SYM + 2];
        e->kind = 3;
        while (sscanf(p, "%129s%n", tok, &used) == 1) {
          /* A token longer than tok is cut, the rest left in p: a malformed line, not two atoms. */
          if (p[used] && !isspace((unsigned char)p[used])) goto bad;
          if (e->n == TEST_EVENT_MAX || !test_event_atom(e, e->n, tok)) goto bad;
          e->n++;
          p += used;
        }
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
    if (name[0] == '!') {
      if (e->by_hash || !name[1]) goto bad;
      e->refused = 1;
      memmove(name, name + 1, strlen(name));
      if (name[0] == '#') {
        char *iend;
        e->index = strtol(name + 1, &iend, 10);
        if (iend == name + 1 || *iend) goto bad;
        e->by_index = 1;
      }
    }
    snprintf(e->name, sizeof e->name, "%s", name);
    (*n)++;
  }
  fclose(f);
  return ev;
bad:
  fprintf(stderr, "events: %s:%d: not '<frame>[+<delay ms>] float <receive> <value>', '<frame>[+<delay ms>] bang "
          "<receive>', '<frame>[+<delay ms>] list <receive | 0xHASH> <value>...' or '<frame>[+<delay ms>] msg "
          "<receive | 0xHASH> <f:value | s:symbol | b>...' with frame a multiple of 64, in order: %s",
          path, lineno, line);
  exit(2);
}

#endif
