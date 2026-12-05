/* The expected strings of `makefilename` (Pd 0.56-5, src/x_connective.c at pure-data f009fd8d) on the image's
 * glibc: `_formatscan` and the float / symbol / bang methods copied with the outlet replaced by a print. Each
 * row is `format TAB kind TAB input TAB output` (kind f = a float, s = a symbol, b = a bang; output empty =
 * nothing is sent, `!` = the format is refused by Pd's scan). The unit tests of
 * crates/pdlang-control/src/control/makefilename.rs read glibc_rows.tsv, made by
 *   ci/container.sh run sh -c 'cc -O0 -o "$SCRATCH_DIR/glibc_rows" crates/pdlang-control/testdata/mkfn-cycle197/glibc_rows.c \
 *       && "$SCRATCH_DIR/glibc_rows" > "$SCRATCH_DIR/glibc_rows.tsv"'
 * and copied beside this file. */
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define MAXPDSTRING 1000
typedef float t_float;
typedef long t_int;
typedef enum { NONE = 0, INT, UINT, FLOAT, STRING, POINTER } t_printtype;
typedef struct {
    const char *x_format;
    int x_long;
    t_printtype x_accept;
} t_makefilename;

static const char *_formatscan(t_makefilename *x, const char *str, t_printtype *typ)
{
    int infmt = 0;
    for (; *str; str++) {
        if (!infmt && *str == '%') {
            infmt = 1;
            continue;
        }
        if (infmt) {
            if (*str == '%') {
                infmt = 0;
                continue;
            }
            if (strchr("+- #.0123456789hlL", *str) != 0) {
                if (*str == 'l')
                    x->x_long = 1;
                continue;
            }
            if (*str == 's') { *typ = STRING; return str; }
            if (strchr("fFgGeEaA", *str) != 0) { *typ = FLOAT; return str; }
            if (strchr("dic", *str) != 0) { *typ = INT; return str; }
            if (strchr("ouxX", *str) != 0) { *typ = UINT; return str; }
            if (strchr("p", *str) != 0) { *typ = POINTER; return str; }
        }
    }
    *typ = NONE;
    return str;
}

static void makefilename_scanformat(t_makefilename *x)
{
    const char *str;
    t_printtype typ;
    x->x_long = 0;
    str = _formatscan(x, x->x_format, &typ);
    x->x_accept = typ;
    if (str && (NONE != typ)) {
        str = _formatscan(x, str, &typ);
        if (NONE != typ)
            x->x_format = 0;
    }
}

/* The output with every byte outside printable ASCII, and a backslash, written as \xHH. */
static void out(const char *fmt, const char *kind, const char *in, const char *buf)
{
    const unsigned char *p;
    printf("%s\t%s\t%s\t", fmt, kind, in);
    for (p = (const unsigned char *)buf; *p; p++) {
        if (*p < 0x20 || *p >= 0x7f || *p == '\\')
            printf("\\x%02x", *p);
        else
            putchar(*p);
    }
    putchar('\n');
}

static void row_float(const char *fmt, const char *in)
{
#define CLAMP(var, min, max) (var>(t_float)max)?max:(var<(t_float)min)?min:var
    t_makefilename x = { fmt, 0, NONE };
    char buf[MAXPDSTRING];
    t_float f = (t_float)strtod(in, 0);
    makefilename_scanformat(&x);
    if (!x.x_format) { out(fmt, "f", in, "!"); return; }
    switch (x.x_accept) {
    case NONE: sprintf(buf, "%s", x.x_format); break;
    case INT:
        if (x.x_long) { long int i = CLAMP(f, LONG_MIN, LONG_MAX); sprintf(buf, x.x_format, i); }
        else { int i = CLAMP(f, INT_MIN, INT_MAX); sprintf(buf, x.x_format, i); }
        break;
    case UINT:
        if (x.x_long) { unsigned long int i = CLAMP(f, 0, ULONG_MAX); sprintf(buf, x.x_format, i); }
        else { unsigned int i = CLAMP(f, 0, UINT_MAX); sprintf(buf, x.x_format, i); }
        break;
    case POINTER: sprintf(buf, x.x_format, (t_int)f); break;
    case FLOAT: sprintf(buf, x.x_format, f); break;
    case STRING: {
        char buf2[MAXPDSTRING];
        sprintf(buf2, "%g", f);
        sprintf(buf, x.x_format, buf2);
        break;
    }
    default: sprintf(buf, "%s", x.x_format);
    }
    out(fmt, "f", in, buf);
}

static void row_symbol(const char *fmt, const char *s)
{
    t_makefilename x = { fmt, 0, NONE };
    char buf[MAXPDSTRING];
    makefilename_scanformat(&x);
    if (!x.x_format) { out(fmt, "s", s, "!"); return; }
    switch (x.x_accept) {
    case STRING: case POINTER: sprintf(buf, x.x_format, s); break;
    case INT: case UINT: sprintf(buf, x.x_format, 0); break;
    case FLOAT: sprintf(buf, x.x_format, 0.); break;
    default: sprintf(buf, "%s", x.x_format);
    }
    out(fmt, "s", s, buf);
}

static void row_bang(const char *fmt)
{
    t_makefilename x = { fmt, 0, NONE };
    char buf[MAXPDSTRING];
    makefilename_scanformat(&x);
    if (!x.x_format) { out(fmt, "b", "", "!"); return; }
    switch (x.x_accept) {
    case INT: case UINT: sprintf(buf, x.x_format, 0); break;
    case FLOAT: sprintf(buf, x.x_format, 0.); break;
    default: sprintf(buf, "%s", x.x_format);
    }
    out(fmt, "b", "", buf);
}

int main(void)
{
    static const char *ints[] = {
        "%d", "%i", "%5d", "%-5d|", "%05d", "%+d", "% d", "%.2d", "%.3d", "%02d", "%.0d", "%+.3d", "%-+6.2d|",
        "% 05d", "%ld", "%hd", "%hhd", "%lld", "x%dy", "100%%-%d", "%%%d%%", "%c", "%3c|", "%-3c|", "a%cb",
        "file.%d", ":%.2d", "%8.3d|", "%0-4d|", "%#d",
    };
    static const char *uints[] = {
        "%u", "%o", "%x", "%X", "%02x", "%#x", "%#X", "%#o", "%#.0o", "%.0x", "%08X", "%-6x|", "%lu", "%lx",
        "%hu", "%hhx", "0x%X", "%#10x|", "%#010x", "%.4x", "%5.3o|", "1/%u",
    };
    static const char *floats[] = {
        "%f", "%F", "%e", "%E", "%g", "%G", "%.0f", "%.2f", "%#.0f", "%10.3f|", "%-10.2e|", "%+e", "%.3e",
        "%.0e", "%#.0e", "%.10g", "%.1g", "%.0g", "%#g", "%#.3g", "%+g", "% g", "%010.2f", "%-+8.1f|", "%lf",
        "%.20f", "%.15e", "%5g|", "%G", "%.30g",
    };
    static const char *strs[] = {
        "%s", "%s-x", "pre-%s-post", "%10s|", "%-10s|", "%.2s", "%5.1s|", "%%s=%s", "%s-sr", "%s0", "%sbb",
    };
    static const char *none[] = {
        "abc", "100%%", "%%d", "a%", "%5",
    };
    static const char *bad[] = {
        "%d%d", "%s%s", "%d-%x", "%f%%%g",
    };
    static const char *fin[] = {
        "0", "1", "-1", "7", "9", "10", "59", "100", "255", "999", "1000", "-0.5", "0.5", "0.9999", "-1.5", "2.5",
        "3.14159", "-3.75", "65", "300", "1e10", "-1e10", "1234567", "16777217", "0.1", "1e-05", "123456789",
        "1e20", "-0", "0.000123", "99999.5", "1e+38", "4294967296", "2147483520", "-2147483648", "1e-40",
    };
    static const char *syms[] = { "foo", "", "a-b", "C" };
    unsigned i, j;
    for (i = 0; i < sizeof ints / sizeof *ints; i++) {
        for (j = 0; j < sizeof fin / sizeof *fin; j++) row_float(ints[i], fin[j]);
        row_symbol(ints[i], "foo");
        row_bang(ints[i]);
    }
    for (i = 0; i < sizeof uints / sizeof *uints; i++) {
        for (j = 0; j < sizeof fin / sizeof *fin; j++) row_float(uints[i], fin[j]);
        row_symbol(uints[i], "foo");
        row_bang(uints[i]);
    }
    for (i = 0; i < sizeof floats / sizeof *floats; i++) {
        for (j = 0; j < sizeof fin / sizeof *fin; j++) row_float(floats[i], fin[j]);
        row_symbol(floats[i], "foo");
        row_bang(floats[i]);
    }
    for (i = 0; i < sizeof strs / sizeof *strs; i++) {
        for (j = 0; j < sizeof fin / sizeof *fin; j++) row_float(strs[i], fin[j]);
        for (j = 0; j < sizeof syms / sizeof *syms; j++) row_symbol(strs[i], syms[j]);
        row_bang(strs[i]);
    }
    for (i = 0; i < sizeof none / sizeof *none; i++) {
        row_float(none[i], "3");
        row_symbol(none[i], "foo");
        row_bang(none[i]);
    }
    for (i = 0; i < sizeof bad / sizeof *bad; i++) {
        row_float(bad[i], "3");
        row_symbol(bad[i], "foo");
        row_bang(bad[i]);
    }
    return 0;
}
