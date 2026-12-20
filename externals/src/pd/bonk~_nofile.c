/* bonk~ built without the file system: externals/src/pd/bonk~.c (Pd's extra/bonk~/bonk~.c) included with its seven
 * file calls renamed to the stubs below, each failing as Pd's call does for a missing file (canvas_open -1, fopen and
 * fdopen NULL, fscanf EOF), so a `read` or `write` that reached one would post Pd's own `<name>: open failed` or
 * `<name>: couldn't create`. The compiler refuses both messages, so a built patch never reaches a stub.
 * The renames are macros defined after <stdio.h>: a -D on the command line would also rename glibc's declarations,
 * whose asm labels keep the calls on libc's symbols (`__isoc99_fscanf`). */
#include <stdio.h>
#include <string.h>
#include "m_pd.h"

static FILE *pdlang_nofile_fopen(const char *name, const char *mode)
{
    (void)name;
    (void)mode;
    return 0;
}

static FILE *pdlang_nofile_fdopen(int fd, const char *mode)
{
    (void)fd;
    (void)mode;
    return 0;
}

static int pdlang_nofile_fclose(FILE *f)
{
    (void)f;
    return 0;
}

static int pdlang_nofile_fscanf(FILE *f, const char *fmt, ...)
{
    (void)f;
    (void)fmt;
    return EOF;
}

static int pdlang_nofile_canvas_open(const t_canvas *x, const char *name, const char *ext, char *dirresult,
    char **nameresult, unsigned int size, int bin)
{
    (void)x;
    (void)name;
    (void)ext;
    (void)dirresult;
    (void)nameresult;
    (void)size;
    (void)bin;
    return -1;
}

static void pdlang_nofile_canvas_makefilename(const t_canvas *c, const char *file, char *result, int resultsize)
{
    (void)c;
    if (resultsize <= 0)
        return;
    strncpy(result, file, resultsize - 1);
    result[resultsize - 1] = 0;
}

static void pdlang_nofile_sys_bashfilename(const char *from, char *to)
{
    if (from != to)
        memmove(to, from, strlen(from) + 1);
}

#define fopen pdlang_nofile_fopen
#define fdopen pdlang_nofile_fdopen
#define fclose pdlang_nofile_fclose
#define fscanf pdlang_nofile_fscanf
#define canvas_open pdlang_nofile_canvas_open
#define canvas_makefilename pdlang_nofile_canvas_makefilename
#define sys_bashfilename pdlang_nofile_sys_bashfilename
#include "bonk~.c"
