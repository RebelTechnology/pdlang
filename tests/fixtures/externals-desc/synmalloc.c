/* A synthetic external that allocates with malloc, which the externals runtime serves from its heap (pdlang_ext_malloc): the
 * generator counts the block in heap_ctor. A test input, not a library class. */
#include "m_pd.h"
#include <stdlib.h>

static t_class *synmalloc_class;
typedef struct _synmalloc { t_object x_obj; float *x_buf; } t_synmalloc;

static void *synmalloc_new(void)
{
    t_synmalloc *x = (t_synmalloc *)pd_new(synmalloc_class);
    x->x_buf = (float *)malloc(64 * sizeof(float));
    return x;
}

void synmalloc_setup(void)
{
    synmalloc_class = class_new(gensym("synmalloc"), (t_newmethod)synmalloc_new, 0, sizeof(t_synmalloc), 0, 0);
}
