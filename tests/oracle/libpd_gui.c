/* tests/oracle/libpd_gui.c: the `-fhost-gui` oracle: renders a patch with vanilla Pd (libpd) as libpd_render.c
 * does, acting on its GUI and message boxes by id and printing each box's displayed value
 * (docs/DESIGN-host-gui.md section 5).
 *
 * Usage: <exe> [--gui <patch.gui>] [--sends <name>[,<name>...]] <patch.pd> <out.f32> <out.trace> <sample rate>
 *        <frames> [<patch.events>]
 *
 * The render, the console trace, the host events (tests/events.h) and --sends are libpd_render.c's, which this file
 * includes unchanged (its main renamed); one tick a call, no --host-block. On top of that:
 * - The box table: the listed boxes of docs/DESIGN-host-gui.md section 2, found by walking each canvas's gl_list
 *   (box k of a canvas is its k-th t_gobj, the index `#X connect` uses: src/g_editor.c:4558), depth first in file
 *   order, a sub-patch's, graph's or abstraction instance's boxes (its t_canvas) at the place of its box, with the
 *   id path as pdlang's box table gives it. The class is the object's Pd class (`pd_class(...)->c_name`); the old
 *   dials `hdl` / `vdl` are radios with x_compat set, an atom box's kind its a_flavor.
 * - The user actions of --gui's events (tests/gui_events.h), before the tick that starts at their frame, after the
 *   tick's host events: a bng click, a tgl click and a radio's cell through the class's `click` method
 *   (pd_typedmess, as Pd's mouse path; a radio's at the cell's canvas pixel); a tgl float, a slider, nbx or old
 *   dial value as the class's `set` then its output (the bang method; a tgl's toggle_fout tail written out, its bang
 *   would flip it), after section 3's clip (sliders to min..max, radios and dials to a cell); an atom box by pd_float
 *   / pd_symbol / pd_list; a message box's `click` method. Never a slider's or nbx's `click`: it ends with
 *   glist_grab, which needs the window's editor (none here; it segfaults). An event the box's class takes no such
 *   input for fails the render (exit 3); a `!` event (expected refused by the host) is skipped.
 * - The displayed values, read from each listed box's struct (g_all_guis.h, Pd's own copy beside this file) or its
 *   binbuf (an atom box): tgl x_on, sliders x_fval, nbx x_val, radios x_fval, old dials x_on, vu x_fr and x_fp; a bng
 *   has none, its bangs are counted by wrapping its x_draw (bng_set draws an update with x_flashed set at each bang).
 *   Each box's value is read after every tick and compared with the tick before; a change keeps the tick's start
 *   as the box's time. After each tick, after the tick's console lines, a line "<ms>\tgui <id>: <atoms>" (atoms as
 *   tests/host.c prints pdlang_host_gui's: floats %g, a symbol as written, `bang` for a bng) for each box whose value
 *   differs from the last line printed for it (a bng: that banged since), in table order; after the first tick every
 *   value box, unchanged ones with time 0. <ms> is the box's last change.
 */
#define main libpd_render_main
#include "libpd_render.c"
#undef main

#include "m_imp.h"
#include "g_canvas.h"
#include "g_all_guis.h"
#include "../gui_events.h"

/* The head of g_text.c's private t_gatom (src/g_text.c:581-585): its t_text, then the flavor, A_FLOAT, A_SYMBOL or
 * A_NULL for a listbox. */
typedef struct {
  t_text a_text;
  int a_flavor;
} gatom_head;

enum { K_BNG, K_TGL, K_SLIDER, K_NBX, K_RADIO, K_DIAL, K_FLOATATOM, K_SYMBOLATOM, K_LISTBOX, K_MSG, K_VU };
static const char *const k_cls[] = {"bng", "tgl", "hsl", "nbx", "hradio", "hdl", "floatatom", "symbolatom", "listbox",
                                     "msg", "vu"};

#define VAL_MAX TEST_EVENT_MAX /* the atoms a box's value holds (a listbox's beyond it fail the render) */

typedef struct {
  int n;
  t_atom a[VAL_MAX];
} value;

typedef struct {
  t_gobj *obj;
  char id[GUI_ID_MAX];
  const char *cls; /* the canonical class (`vsl`, `vradio`, `vdl` for the vertical ones) */
  int kind;
  t_glist *glist; /* the canvas holding the box */
  int bangs;      /* a bng: its bangs so far */
  value now, last; /* the value after the last tick, and the one last printed (a bng: bangs in last.n) */
  double ms;       /* the start of the tick of the last change */
  int printed;     /* a line was printed for it */
} gbox;

#define MAX_BOXES 1024
static gbox g_box[MAX_BOXES];
static int g_nbox;
static t_iemfunptr g_bng_draw;

static const char *cls_name(t_gobj *y) { return pd_class(&y->g_pd)->c_name->s_name; }

static void bng_draw_counted(void *x, t_glist *gl, int mode) {
  if (mode == IEM_GUI_DRAW_MODE_UPDATE && ((t_bng *)x)->x_flashed)
    for (int i = 0; i < g_nbox; i++)
      if (g_box[i].obj == (t_gobj *)x) g_box[i].bangs++;
  g_bng_draw(x, gl, mode);
}

/* The listed kind of box y, its canonical class in *cls; -1 for a box that is not listed. */
static int kind_of(t_gobj *y, const char **cls) {
  const char *c = cls_name(y);
  int k = -1;
  if (!strcmp(c, "bng")) k = K_BNG;
  else if (!strcmp(c, "tgl")) k = K_TGL;
  else if (!strcmp(c, "hsl") || !strcmp(c, "vsl")) k = K_SLIDER;
  else if (!strcmp(c, "nbx")) k = K_NBX;
  else if (!strcmp(c, "hradio")) k = ((t_radio *)y)->x_compat ? K_DIAL : K_RADIO;
  else if (!strcmp(c, "vu")) k = K_VU;
  else if (!strcmp(c, "message")) k = K_MSG;
  else if (!strcmp(c, "gatom")) {
    int f = ((gatom_head *)y)->a_flavor;
    k = f == A_FLOAT ? K_FLOATATOM : f == A_SYMBOL ? K_SYMBOLATOM : K_LISTBOX;
  }
  if (k < 0) return -1;
  *cls = k_cls[k];
  if (!strcmp(c, "vsl")) *cls = "vsl";
  if (k == K_RADIO || k == K_DIAL) {
    int vert = ((t_radio *)y)->x_orientation == vertical;
    *cls = k == K_RADIO ? (vert ? "vradio" : "hradio") : (vert ? "vdl" : "hdl");
  }
  return k;
}

/* Add canvas g's listed boxes, and its sub-canvases' at their places, to the table; `prefix` is g's id path ("" for
 * the root). Exits 2 past MAX_BOXES. */
static void walk(t_glist *g, const char *prefix) {
  int k = 0;
  for (t_gobj *y = g->gl_list; y; y = y->g_next, k++) {
    char id[GUI_ID_MAX];
    snprintf(id, sizeof id, "%s%s%d", prefix, *prefix ? "/" : "", k);
    if (pd_class(&y->g_pd) == canvas_class) {
      walk((t_glist *)y, id);
      continue;
    }
    const char *cls;
    int kind = kind_of(y, &cls);
    if (kind < 0) continue;
    if (g_nbox == MAX_BOXES) { fprintf(stderr, "libpd_gui: more than %d listed boxes\n", MAX_BOXES); exit(2); }
    gbox *b = &g_box[g_nbox++];
    memset(b, 0, sizeof *b);
    b->obj = y;
    snprintf(b->id, sizeof b->id, "%s", id);
    b->cls = cls;
    b->kind = kind;
    b->glist = g;
    if (kind == K_BNG) {
      t_iemgui *gui = (t_iemgui *)y;
      g_bng_draw = gui->x_draw;
      gui->x_draw = bng_draw_counted;
    }
  }
}

static void set_float(value *v, int i, t_float f) { SETFLOAT(&v->a[i], f); }

/* Box b's displayed value now into b->now; exits 2 on a listbox of more than VAL_MAX atoms. */
static void read_value(gbox *b) {
  value *v = &b->now;
  t_gobj *y = b->obj;
  v->n = 1;
  switch (b->kind) {
    case K_BNG: v->n = 0; break;
    case K_TGL: set_float(v, 0, ((t_toggle *)y)->x_on); break;
    case K_SLIDER: set_float(v, 0, ((t_slider *)y)->x_fval); break;
    case K_NBX: set_float(v, 0, ((t_my_numbox *)y)->x_val); break;
    case K_RADIO: set_float(v, 0, ((t_radio *)y)->x_fval); break;
    case K_DIAL: set_float(v, 0, (t_float)((t_radio *)y)->x_on); break;
    case K_VU:
      v->n = 2;
      set_float(v, 0, ((t_vu *)y)->x_fr);
      set_float(v, 1, ((t_vu *)y)->x_fp);
      break;
    case K_MSG: v->n = 0; break;
    default: {
      t_binbuf *bb = ((t_text *)y)->te_binbuf;
      int n = binbuf_getnatom(bb);
      if (n > VAL_MAX) {
        fprintf(stderr, "libpd_gui: box %s holds %d atoms, more than %d\n", b->id, n, VAL_MAX);
        exit(2);
      }
      v->n = n;
      memcpy(v->a, binbuf_getvec(bb), (size_t)n * sizeof(t_atom));
    }
  }
}

/* 1 when a and b differ: the count, an atom's type, a float's bits or a symbol. */
static int value_differs(const value *a, const value *b) {
  if (a->n != b->n) return 1;
  for (int i = 0; i < a->n; i++) {
    if (a->a[i].a_type != b->a[i].a_type) return 1;
    if (a->a[i].a_type == A_FLOAT) {
      t_float x = a->a[i].a_w.w_float, y = b->a[i].a_w.w_float;
      if (memcmp(&x, &y, sizeof x)) return 1;
    } else if (a->a[i].a_w.w_symbol != b->a[i].a_w.w_symbol) {
      return 1;
    }
  }
  return 0;
}

/* After tick `k`: each box's value, its time when it changed since the tick before, then the display lines. */
static void report(long k, int sr) {
  double ms = 1000.0 * (double)k * TICK / sr;
  for (int i = 0; i < g_nbox; i++) {
    gbox *b = &g_box[i];
    if (b->kind == K_MSG) continue;
    value before = b->now;
    read_value(b);
    if (b->kind == K_BNG) {
      if (b->bangs != b->last.n) {
        b->ms = ms;
        fprintf(g_trace, "%.3f\tgui %s: bang\n", b->ms, b->id);
        b->last.n = b->bangs;
      }
      continue;
    }
    if (k > 0 && value_differs(&before, &b->now)) b->ms = ms;
    if (b->printed && !value_differs(&b->last, &b->now)) continue;
    fprintf(g_trace, "%.3f\tgui %s:", b->ms, b->id);
    for (int j = 0; j < b->now.n; j++) {
      if (b->now.a[j].a_type == A_FLOAT) fprintf(g_trace, " %g", (double)b->now.a[j].a_w.w_float);
      else if (b->now.a[j].a_type == A_SYMBOL) fprintf(g_trace, " %s", b->now.a[j].a_w.w_symbol->s_name);
    }
    fputc('\n', g_trace);
    b->last = b->now;
    b->printed = 1;
  }
}

static gbox *box_of(const char *id) {
  for (int i = 0; i < g_nbox; i++)
    if (!strcmp(g_box[i].id, id)) return &g_box[i];
  return NULL;
}

static void click_at(t_gobj *y, t_float x, t_float yy) {
  t_atom a[5];
  SETFLOAT(a, x);
  SETFLOAT(a + 1, yy);
  SETFLOAT(a + 2, 0);
  SETFLOAT(a + 3, 0);
  SETFLOAT(a + 4, 0);
  pd_typedmess(&y->g_pd, gensym("click"), 5, a);
}

/* The class's `set` method, then its output: the bang method, or a tgl's toggle_fout tail (src/g_toggle.c:264-270). */
static void set_and_output(gbox *b, t_float f) {
  t_iemgui *g = (t_iemgui *)b->obj;
  t_atom a;
  SETFLOAT(&a, f);
  pd_typedmess(&g->x_obj.ob_pd, gensym("set"), 1, &a);
  if (b->kind == K_TGL) {
    t_float on = ((t_toggle *)g)->x_on;
    outlet_float(g->x_obj.ob_outlet, on);
    if (g->x_fsf.x_snd_able && g->x_snd->s_thing) pd_float(g->x_snd->s_thing, on);
  } else {
    pd_bang(&g->x_obj.ob_pd);
  }
}

/* Perform gui event e; 0, or 3 for an event the box takes no such input for. */
static int act(const gui_event *e, int i) {
  gbox *b = box_of(e->id);
  if (!b) {
    fprintf(stderr, "libpd_gui: gui event %d (frame %ld): no listed box %s\n", i + 1, e->frame, e->id);
    return 3;
  }
  int one_float = e->n == 1 && e->type[0] == TEST_ATOM_FLOAT;
  t_float f = one_float ? e->value[0] : 0;
  int ok = 1;
  if (e->click) {
    ok = b->kind == K_MSG;
    if (ok) click_at(b->obj, 0, 0);
  } else {
    switch (b->kind) {
      case K_BNG:
        ok = e->n == 0;
        if (ok) click_at(b->obj, 0, 0);
        break;
      case K_TGL:
        ok = e->n == 0 || one_float;
        if (e->n == 0) click_at(b->obj, 0, 0);
        else if (ok) set_and_output(b, f);
        break;
      case K_SLIDER: {
        t_slider *s = (t_slider *)b->obj;
        double lo = s->x_min < s->x_max ? s->x_min : s->x_max, hi = s->x_min < s->x_max ? s->x_max : s->x_min;
        ok = one_float;
        if (ok) set_and_output(b, f < lo ? (t_float)lo : f > hi ? (t_float)hi : f);
        break;
      }
      case K_NBX:
        ok = one_float;
        if (ok) set_and_output(b, f);
        break;
      case K_RADIO:
      case K_DIAL: {
        t_radio *r = (t_radio *)b->obj;
        int cell = (int)f;
        if (cell < 0) cell = 0;
        if (cell >= r->x_number) cell = r->x_number - 1;
        ok = one_float;
        if (!ok) break;
        if (b->kind == K_DIAL) {
          set_and_output(b, (t_float)cell);
        } else {
          /* radio_click (src/g_radio.c:499-515) at the middle of the cell's pixels */
          int x0 = text_xpix(&r->x_gui.x_obj, b->glist), y0 = text_ypix(&r->x_gui.x_obj, b->glist);
          if (r->x_orientation == vertical) click_at(b->obj, x0, y0 + cell * r->x_gui.x_h + r->x_gui.x_h / 2);
          else click_at(b->obj, x0 + cell * r->x_gui.x_w + r->x_gui.x_w / 2, y0);
        }
        break;
      }
      case K_FLOATATOM:
        ok = one_float;
        if (ok) pd_float(&b->obj->g_pd, f);
        break;
      case K_SYMBOLATOM:
        ok = e->n == 1 && e->type[0] == TEST_ATOM_SYMBOL;
        if (ok) pd_symbol(&b->obj->g_pd, gensym(e->sym[0]));
        break;
      case K_LISTBOX: {
        t_atom a[TEST_EVENT_MAX];
        ok = e->n > 0;
        for (int j = 0; j < e->n; j++) {
          if (e->type[j] == TEST_ATOM_FLOAT) SETFLOAT(&a[j], e->value[j]);
          else SETSYMBOL(&a[j], gensym(e->sym[j]));
        }
        if (ok) pd_list(&b->obj->g_pd, &s_list, e->n, a);
        break;
      }
      default:
        ok = 0;
    }
  }
  if (!ok) {
    fprintf(stderr, "libpd_gui: gui event %d (frame %ld): box %s (%s) takes no %s of %d atom(s)\n", i + 1, e->frame,
            e->id, b->cls, e->click ? "click" : "user action", e->n);
    return 3;
  }
  return 0;
}

static gui_event *g_gev;
static int g_ngev, g_gnext;

/* Perform every gui event whose frame is at or before `done`; 0, or the exit code of a refused event. */
static int gui_events(long done) {
  for (; g_gnext < g_ngev && g_gev[g_gnext].frame <= done; g_gnext++) {
    const gui_event *e = &g_gev[g_gnext];
    if (e->refused) continue; /* expected refused by the host: it reaches no box */
    if (e->delay_ms != 0) {
      fprintf(stderr, "libpd_gui: gui event %d (frame %ld): a delay, which Pd has no meaning for: it acts at the "
              "tick\n", g_gnext + 1, e->frame);
      return 3;
    }
    int rc = act(e, g_gnext);
    if (rc) return rc;
  }
  return 0;
}

int main(int argc, char **argv) {
  const char *gui = NULL;
  while (argc > 1 && strncmp(argv[1], "--", 2) == 0) {
    if (argc > 2 && strcmp(argv[1], "--gui") == 0) {
      gui = argv[2];
    } else if (argc > 2 && strcmp(argv[1], "--sends") == 0) {
      if (parse_sends(argv[2])) { fprintf(stderr, "libpd_gui: --sends %s: not send names\n", argv[2]); return 2; }
    } else {
      break;
    }
    argv[2] = argv[0];
    argv += 2;
    argc -= 2;
  }
  if (argc != 6 && argc != 7) {
    fprintf(stderr, "usage: %s [--gui <patch.gui>] [--sends <names>] <patch.pd> <out.f32> <out.trace> <sample rate> "
            "<frames> [<patch.events>]\n", argv[0]);
    return 2;
  }
  int sr = atoi(argv[4]);
  long frames = atol(argv[5]);
  g_ev = test_events_read(argc == 7 ? argv[6] : NULL, &g_nev);
  g_gev = gui_events_read(gui, &g_ngev);
  g_trace = fopen(argv[3], "w");
  FILE *out = fopen(argv[2], "wb");
  if (!out || !g_trace) { fprintf(stderr, "cannot open output\n"); return 2; }
  libpd_set_printhook(quiet_hook); /* libpd's start-up banner is not part of the trace */
  libpd_init();
  libpd_set_printhook(print_hook);
  libpd_init_audio(2, 2, sr);
  char dir[4096], base[1024];
  const char *slash = strrchr(argv[1], '/');
  if (slash) {
    snprintf(dir, sizeof dir, "%.*s", (int)(slash - argv[1]), argv[1]);
    snprintf(base, sizeof base, "%s", slash + 1);
  } else {
    snprintf(dir, sizeof dir, ".");
    snprintf(base, sizeof base, "%s", argv[1]);
  }
  libpd_start_message(1);
  libpd_add_float(1.0f);
  libpd_finish_message("pd", "dsp");
  t_canvas *patch = libpd_openfile(base, dir);
  if (!patch) { fprintf(stderr, "cannot open %s\n", argv[1]); return 4; }
  map_dollar_zero(libpd_getdollarzero(patch));
  if (g_nsend) {
    libpd_set_banghook(send_bang);
    libpd_set_floathook(send_float);
    libpd_set_symbolhook(send_symbol);
    libpd_set_listhook(send_list);
    libpd_set_messagehook(send_message);
    for (int i = 0; i < g_nsend; i++) libpd_bind(g_sendname[i]);
  }
  walk(patch, "");
  /* A bng that banged during the load (a loadbang into it) still shows its flash (bng_set's x_flashed, cleared by
   * its hold clock after at least 10 ms): one bang, reported after the first tick as pdlang reports the bangs of
   * pdlang_init. */
  for (int i = 0; i < g_nbox; i++) {
    read_value(&g_box[i]);
    if (g_box[i].kind == K_BNG && ((t_bng *)g_box[i].obj)->x_flashed) g_box[i].bangs = 1;
  }
  long ticks = (frames + TICK - 1) / TICK;
  float *all = calloc((size_t)ticks * TICK * 2, sizeof(float));
  if (!all) { fprintf(stderr, "out of memory\n"); return 2; }
  int rc = 0;
  for (long k = 0; k < ticks && !rc; k++) {
    rc = send_events(k * TICK);
    if (!rc) rc = gui_events(k * TICK);
    if (!rc) {
      run_tick(k, all, k * TICK);
      report(k, sr);
    }
  }
  if (!rc) fwrite(all, sizeof(float), 2 * (size_t)frames, out);
  libpd_closefile(patch);
  fclose(out);
  fclose(g_trace);
  free(all);
  free(g_ev);
  free(g_gev);
  if (rc) return rc;
  if (g_errors) { fprintf(stderr, "%d objects could not be created\n", g_errors); return 5; }
  return 0;
}
