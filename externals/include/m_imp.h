/* m_imp.h: the externals runtime's own declarations of the functions Pd 0.56-5's internal header m_imp.h gives an external (its
 * src/m_imp.h at f009fd8d), for the sources that include it by name. It is not Pd's header: Pd's defines `struct _class`
 * with Pd's layout, which is not the runtime's (externals/extrt/extrt.c keeps its own class record), so a source that
 * reads a class's fields (`c_name`, `c_wb`, ...) would read the wrong memory. Here `t_class` stays opaque, as m_pd.h
 * leaves it: such a source does not compile, and the descriptor generator names that error as its refusal.
 *
 * Of the functions below the runtime defines only `obj_findsignalscalar` (the scalar Pd reads at an unconnected signal
 * inlet); a class that calls another one fails to link and is refused for that symbol. */
#ifndef PDLANG_M_IMP_H
#define PDLANG_M_IMP_H

#include "m_pd.h"

#if defined(_LANGUAGE_C_PLUS_PLUS) || defined(__cplusplus)
extern "C" {
#endif

EXTERN void pd_emptylist(t_pd *x);

EXTERN int obj_noutlets(const t_object *x);
EXTERN int obj_ninlets(const t_object *x);
EXTERN t_outconnect *obj_starttraverseoutlet(const t_object *x, t_outlet **op, int nout);
EXTERN t_outconnect *obj_nexttraverseoutlet(t_outconnect *lastconnect, t_object **destp, t_inlet **inletp,
    int *whichp);
EXTERN t_outconnect *obj_connect(t_object *source, int outno, t_object *sink, int inno);
EXTERN void obj_disconnect(t_object *source, int outno, t_object *sink, int inno);
EXTERN int obj_issignalinlet(const t_object *x, int m);
EXTERN int obj_issignaloutlet(const t_object *x, int m);
EXTERN int obj_nsiginlets(const t_object *x);
EXTERN int obj_nsigoutlets(const t_object *x);
EXTERN int obj_siginletindex(const t_object *x, int m);
EXTERN int obj_sigoutletindex(const t_object *x, int m);
EXTERN t_float *obj_findsignalscalar(const t_object *x, int m);

EXTERN t_pd *glob_evalfile(t_pd *ignore, t_symbol *name, t_symbol *dir);
EXTERN void open_via_helppath(const char *name, const char *dir);

#if defined(_LANGUAGE_C_PLUS_PLUS) || defined(__cplusplus)
}
#endif

#endif /* PDLANG_M_IMP_H */
