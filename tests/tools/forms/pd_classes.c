/*
 * Ask vanilla Pd (libpd 0.16.1 = Pd 0.56-5, the static
 * /opt/libpd/lib/libpd.a of the build image) which box names it creates. Driven by tests/tools/forms/vanilla.py.
 *
 *   pd_classes --list
 *       libpd_init(), then one line per method of pd_objectmaker (the factory for "object" boxes), in its table
 *       order:  maker<TAB><name><TAB><arg types as m_pd.h t_atomtype numbers, comma separated>
 *       and a last line  makers<TAB><count>.  The walk reads `struct _class` from the installed m_imp.h of the same
 *       build (c_methods / c_nmethod; libpd is built without PDINSTANCE, checked below). class_doaddmethod
 *       (m_class.c) files a creator named bang / float / symbol / list in the class's own slot instead of the table:
 *       each such slot that differs from a fresh class's default is printed as  slot<TAB><name>.
 *
 *   pd_classes --create <dir> <atom>...
 *       libpd_init(), opens <dir>/p144_empty.pd (an empty canvas the caller writes), sends it
 *       `obj 10 10 <atom>...` (every atom a symbol: the box name, then a subcommand when given) exactly as a
 *       patch file's `#X obj` line does, and reports the box that was added last:
 *         result<TAB>created|notcreated<TAB>class=<Pd class name><TAB>object=<0|1><TAB>in=<k><TAB>out=<k>
 *         <TAB>sigin=<one s|c per inlet><TAB>sigout=<one s|c per outlet>
 *       `notcreated` when Pd printed "couldn't create" (the box is then a broken text object). Every console line
 *       Pd printed is reported first as  pdmsg<TAB><line>.
 *
 *   pd_classes --open <dir> <file.pd> <index>
 *       opens <dir>/<file.pd> as Pd opens a patch and reports top-level object <index> in the same
 *       `result` format: the args probe's box with its creation arguments, partners and subpatch wrapper.
 * One name per process, so a creator that aborts loses only its own row.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "z_libpd.h"
#include "m_imp.h"
#include "g_canvas.h"

#ifdef PDINSTANCE
#error "pd_classes.c reads c_methods as a flat array: libpd must be built without PDINSTANCE"
#endif

static char g_msgs[65536];
static size_t g_len = 0;

static void print_hook(const char *s) {
  size_t n = strlen(s);
  if (g_len + n + 1 < sizeof(g_msgs)) {
    memcpy(g_msgs + g_len, s, n);
    g_len += n;
    g_msgs[g_len] = 0;
  }
}

static int do_list(void) {
  t_class *c = pd_objectmaker;
  int i, j;
  for (i = 0; i < c->c_nmethod; i++) {
    t_methodentry *m = c->c_methods + i;
    printf("maker\t%s\t", m->me_name->s_name);
    for (j = 0; j <= MAXPDARG && m->me_arg[j] != A_NULL; j++) printf(j ? ",%d" : "%d", (int)m->me_arg[j]);
    printf("\n");
  }
  printf("makers\t%d\n", c->c_nmethod);
  /* class_doaddmethod (m_class.c) files a creator named bang / float / symbol / list into the class's own slot,
   * not the method table: report each slot that differs from a fresh class's default */
  {
    t_class *d = class_new(gensym("p144_default_slots"), 0, 0, sizeof(t_object), CLASS_DEFAULT, 0);
    if (c->c_bangmethod != d->c_bangmethod) printf("slot\tbang\n");
    if (c->c_floatmethod != d->c_floatmethod) printf("slot\tfloat\n");
    if (c->c_symbolmethod != d->c_symbolmethod) printf("slot\tsymbol\n");
    if (c->c_listmethod != d->c_listmethod) printf("slot\tlist\n");
    if (c->c_pointermethod != d->c_pointermethod) printf("slot\tpointer\n");
    if (c->c_anymethod != d->c_anymethod) printf("slot-anything\t(loads an abstraction or external by name)\n");
  }
  return 0;
}

static void flush_msgs(void) {
  char *p = g_msgs, *e;
  while (*p) {
    e = strchr(p, '\n');
    if (e) *e = 0;
    if (*p) printf("pdmsg\t%s\n", p);
    if (!e) break;
    p = e + 1;
  }
}

static int do_create(const char *dir, int natoms, char **atoms) {
  t_glist *gl = (t_glist *)libpd_openfile("p144_empty.pd", dir);
  t_gobj *g, *last = 0;
  t_object *ob;
  int i, nin, nout, created;
  if (!gl) {
    printf("result\terror\topenfile failed\n");
    return 3;
  }
  libpd_start_message(natoms + 2);
  libpd_add_float(10);
  libpd_add_float(10);
  for (i = 0; i < natoms; i++) libpd_add_symbol(atoms[i]);
  libpd_finish_message("pd-p144_empty.pd", "obj");
  for (g = gl->gl_list; g; g = g->g_next) last = g;
  created = strstr(g_msgs, "couldn't create") == NULL;
  flush_msgs();
  if (!last) {
    printf("result\tnotcreated\tclass=\tobject=0\tin=0\tout=0\tsigin=\tsigout=\n");
    return 0;
  }
  ob = pd_checkobject(&last->g_pd);
  printf("result\t%s\tclass=%s\tobject=%d", created ? "created" : "notcreated", class_getname(last->g_pd), ob != 0);
  if (!ob) {
    printf("\tin=0\tout=0\tsigin=\tsigout=\n");
    return 0;
  }
  nin = obj_ninlets(ob);
  nout = obj_noutlets(ob);
  printf("\tin=%d\tout=%d\tsigin=", nin, nout);
  for (i = 0; i < nin; i++) putchar(obj_issignalinlet(ob, i) ? 's' : 'c');
  printf("\tsigout=");
  for (i = 0; i < nout; i++) putchar(obj_issignaloutlet(ob, i) ? 's' : 'c');
  printf("\n");
  return 0;
}

/* Open <dir>/<file> as Pd opens a patch file (its `#X obj` text parsed by Pd itself, so
 * creation arguments, `\$` escapes and subpatches are what a saved patch gives) and report the top-level object
 * number <index> in the `result` format of --create; `notcreated` when Pd printed "couldn't create" anywhere. */
static int do_open(const char *dir, const char *file, int index) {
  t_glist *gl = (t_glist *)libpd_openfile(file, dir);
  t_gobj *g;
  t_object *ob;
  int i, nin, nout, created;
  if (!gl) {
    printf("result\terror\topenfile failed\n");
    return 3;
  }
  for (g = gl->gl_list, i = 0; g && i < index; g = g->g_next) i++;
  created = strstr(g_msgs, "couldn't create") == NULL;
  flush_msgs();
  if (!g) {
    printf("result\tnotcreated\tclass=\tobject=0\tin=0\tout=0\tsigin=\tsigout=\n");
    return 0;
  }
  ob = pd_checkobject(&g->g_pd);
  printf("result\t%s\tclass=%s\tobject=%d", created ? "created" : "notcreated", class_getname(g->g_pd), ob != 0);
  if (!ob) {
    printf("\tin=0\tout=0\tsigin=\tsigout=\n");
    return 0;
  }
  nin = obj_ninlets(ob);
  nout = obj_noutlets(ob);
  printf("\tin=%d\tout=%d\tsigin=", nin, nout);
  for (i = 0; i < nin; i++) putchar(obj_issignalinlet(ob, i) ? 's' : 'c');
  printf("\tsigout=");
  for (i = 0; i < nout; i++) putchar(obj_issignaloutlet(ob, i) ? 's' : 'c');
  printf("\n");
  return 0;
}

int main(int argc, char **argv) {
  libpd_set_printhook(print_hook);
  libpd_init();
  g_len = 0; /* drop libpd_init's banner lines (Pd version, the extra objects' versions) */
  g_msgs[0] = 0;
  if (argc == 2 && !strcmp(argv[1], "--list")) return do_list();
  if (argc >= 4 && !strcmp(argv[1], "--create")) return do_create(argv[2], argc - 3, argv + 3);
  if (argc == 5 && !strcmp(argv[1], "--open")) return do_open(argv[2], argv[3], atoi(argv[4]));
  fprintf(stderr, "usage: pd_classes --list | --create <dir> <atom>... | --open <dir> <file.pd> <index>\n");
  return 2;
}
