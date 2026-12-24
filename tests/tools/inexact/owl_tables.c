/* One OwlProgram table set (a FastPowTable.h + FastLogTable.h pair) under a prefix, so the firmware-size set and
 * the fallback set link into one program. OwlProgram's headers name their tables `fast_pow_table` etc.; this
 * file renames them before including the pair. build_owl_hostmath.sh compiles it twice:
 *   -DOWL_TAB_FW -DOWL_POW_H='"<generated pow header>"' -DOWL_LOG_H='"<generated log header>"'  -> fw_*
 *   -DOWL_TAB_FB -DOWL_POW_H='"FastPowTable.h"'         -DOWL_LOG_H='"FastLogTable.h"'          -> fb_*  */
#include <stdint.h>

#if defined(OWL_TAB_FW)
#define fast_pow_precision fw_pow_precision
#define fast_pow_table_size fw_pow_table_size
#define fast_pow_table fw_pow_table
#define fast_log_precision fw_log_precision
#define fast_log_table_size fw_log_table_size
#define fast_log_table fw_log_table
#elif defined(OWL_TAB_FB)
#define fast_pow_precision fb_pow_precision
#define fast_pow_table_size fb_pow_table_size
#define fast_pow_table fb_pow_table
#define fast_log_precision fb_log_precision
#define fast_log_table_size fb_log_table_size
#define fast_log_table fb_log_table
#else
#error "define OWL_TAB_FW or OWL_TAB_FB"
#endif

/* the headers define file-scope const objects, which in C (unlike C++) have external linkage, as
   owl_hostmath.c's extern declarations need */
#include OWL_POW_H
#include OWL_LOG_H
