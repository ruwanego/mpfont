/* mpfont stubs for mplib's optional parts.
 *
 * mp.c references the binary (MPFR) and interval (MPFI) number systems, the
 * PNG backend (cairo/pixman/libpng) and the version strings of those
 * libraries. mpfont builds none of them: only the double and decimal number
 * systems and no PNG output. These definitions satisfy the linker and report
 * a clear error if the code is reached anyway.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "mpconfig.h"
#include <w2c/config.h>
#include "mplib.h"
#include "mpmp.h"
#include "mpmathdouble.h"

/* ---- version strings printed by `mp_show_library_versions` -------------- */

const char *COMPILED_CAIRO_VERSION_STRING = "none";
const char *COMPILED_PIXMAN_VERSION_STRING = "none";
const char *COMPILED_MPFR_VERSION_STRING = "none";
const char *COMPILED_MPFI_VERSION_STRING = "none";
const char *const COMPILED_gmp_version = "none";
int COMPILED__GNU_MP_VERSION = 0;
int COMPILED__GNU_MP_VERSION_MINOR = 0;
int COMPILED__GNU_MP_VERSION_PATCHLEVEL = 0;
const char png_libpng_ver[] = "none";

const char *zlibVersion(void) { return "none"; }
const char *cairo_version_string(void) { return "none"; }
const char *pixman_version_string(void) { return "none"; }
const char *mpfr_get_version(void) { return "none"; }
const char *mpfi_get_version(void) { return "none"; }

/* ---- number systems not built in ---------------------------------------- */

static void *unsupported_math(MP mp, const char *name) {
  fprintf(stderr,
          "mpfont: numbersystem \"%s\" is not built in "
          "(available: double, decimal); using double\n", name);
  return mp_initialize_double_math(mp);
}

void *mp_initialize_binary_math(MP mp) { return unsupported_math(mp, "binary"); }
void *mp_initialize_interval_math(MP mp) { return unsupported_math(mp, "interval"); }

/* ---- PNG backend not built in ------------------------------------------- */

void mp_png_backend_initialize(MP mp) { (void)mp; }
void mp_png_backend_free(MP mp) { (void)mp; }

int mp_png_gr_ship_out(void *hh, const char *options, int standalone) {
  (void)hh; (void)options; (void)standalone;
  fprintf(stderr, "mpfont: outputformat \"png\" is not supported\n");
  return 0;
}

int mp_png_ship_out(void *hh, const char *options) {
  return mp_png_gr_ship_out(hh, options, 1);
}

/* ---- kpathsea helpers declared in shim/w2c/config.h --------------------- */

char *xstrdup(const char *s) {
  size_t n = strlen(s) + 1;
  char *p = malloc(n);
  if (p == NULL) {
    fprintf(stderr, "mpfont: fatal: out of memory\n");
    exit(EXIT_FAILURE);
  }
  return memcpy(p, s, n);
}
