/* g_canvas.h: the externals runtime's own declarations of a few functions and the connection traverser of Pd 0.56-5's internal
 * header g_canvas.h (its src/g_canvas.h at f009fd8d), for the sources that include it by name. It is not Pd's header:
 * Pd's defines `struct _glist` (a canvas) and the editor's records with Pd's layout, and the runtime has no canvas, only
 * the placeholder `canvas_getcurrent` returns. Here `t_glist` stays opaque, as m_pd.h leaves it, so a source that reads
 * a canvas's fields (`gl_edit`, `gl_zoom`, `gl_owner`, ...) does not compile, and the descriptor generator names that
 * error as its refusal.
 *
 * The connection traverser is the runtime's: `linetraverser_start` / `linetraverser_next` walk the signal connections of
 * the compiled patch's external boxes, one for each signal inlet the compiler connected (an `s` of the inlet kinds it
 * passed to `pdlang_ext_new`), whatever canvas is given. A connection's source is not an external, so `tr_ob` is 0 and
 * `tr_outlet` a signal outlet of no object: what a class asks of a connection into one of its inlets (`tr_ob2`,
 * `tr_inno`, `outlet_getsymbol(tr_outlet)`, ELSE's and cyclone's "magic") is answered as Pd answers it. The other
 * functions are declared only: the runtime does not define them (they draw, or read a canvas), so a class that calls one
 * fails to link and is refused for that symbol. */
#ifndef PDLANG_G_CANVAS_H
#define PDLANG_G_CANVAS_H

#include "m_pd.h"

#if defined(_LANGUAGE_C_PLUS_PLUS) || defined(__cplusplus)
extern "C" {
#endif

/* the fields of Pd's record, by Pd's names; the runtime sets tr_x, tr_ob (0), tr_outno (0), tr_ob2, tr_outlet,
 * tr_inlet (0 for an object's own first inlet) and tr_inno, and keeps its place in tr_nextoutno and tr_nin */
typedef struct _linetraverser
{
    t_canvas *tr_x;
    t_object *tr_ob;
    int tr_nout;
    int tr_outno;
    t_object *tr_ob2;
    t_outlet *tr_outlet;
    t_inlet *tr_inlet;
    int tr_nin;
    int tr_inno;
    int tr_x11, tr_y11, tr_x12, tr_y12;
    int tr_x21, tr_y21, tr_x22, tr_y22;
    int tr_lx1, tr_ly1, tr_lx2, tr_ly2;
    t_outconnect *tr_nextoc;
    int tr_nextoutno;
} t_linetraverser;

EXTERN void linetraverser_start(t_linetraverser *t, t_canvas *x);
EXTERN t_outconnect *linetraverser_next(t_linetraverser *t);
EXTERN void linetraverser_skipobject(t_linetraverser *t);

typedef void (*t_glistmotionfn)(void *z, t_floatarg dx, t_floatarg dy, t_floatarg up);
typedef void (*t_glistkeyfn)(void *z, t_symbol *keysym, t_floatarg key);

EXTERN int gobj_shouldvis(t_gobj *x, struct _glist *glist);
EXTERN t_canvas *glist_getcanvas(t_glist *x);
EXTERN void glist_grab(t_glist *x, t_gobj *y, t_glistmotionfn motionfn, t_glistkeyfn keyfn, int xpos, int ypos);
EXTERN int glist_isvisible(t_glist *x);
EXTERN int glist_istoplevel(t_glist *x);
EXTERN int glist_getfont(t_glist *x);
EXTERN int glist_getzoom(t_glist *x);
EXTERN void canvas_fixlinesfor(t_canvas *x, t_text *text);
EXTERN void canvas_deletelinesfor(t_canvas *x, t_text *text);
EXTERN void canvas_redraw(t_canvas *x);
EXTERN t_symbol *canvas_realizedollar(t_canvas *x, t_symbol *s);
EXTERN t_canvas *canvas_getrootfor(t_canvas *x);
EXTERN int text_xpix(t_text *x, t_glist *glist);
EXTERN int text_ypix(t_text *x, t_glist *glist);

/* the argument of a class's `loadbang` method, Pd's values: the compiled patch calls the method with LB_LOAD when it
 * loads, in Pd's load order (pdlang's docs/DESIGN-externals.md, "loadbang"); LB_INIT and LB_CLOSE are never sent */
#define LB_LOAD 0
#define LB_INIT 1
#define LB_CLOSE 2

#if defined(_LANGUAGE_C_PLUS_PLUS) || defined(__cplusplus)
}
#endif

#endif /* PDLANG_G_CANVAS_H */
