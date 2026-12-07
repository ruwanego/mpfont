/* mpfont shim for TeX Live's <w2c/config.h>.
 *
 * mplib's CWEB sources include <w2c/config.h>, which in TeX Live pulls in
 * kpathsea's configuration (system headers, `boolean`, `integer64`, ...).
 * mpfont builds mplib without kpathsea, so this header provides only what
 * the tangled sources need. Add to it only when a compile error asks for it.
 */
#ifndef MPFONT_SHIM_W2C_CONFIG_H
#define MPFONT_SHIM_W2C_CONFIG_H

#include <assert.h>
#include <errno.h>
#include <float.h>
#include <limits.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

/* kpathsea's c-auto.h: mp.w includes <unistd.h> (access, R_OK) only if set.
   Both glibc and mingw-w64 provide it. */
#define HAVE_UNISTD_H 1
#include <unistd.h>

/* web2c: 64-bit integer type */
typedef int64_t integer64;

/* kpathsea: strdup that exits on out-of-memory (used by psout.w).
   mp.w defines its own xstrdup macro after this header; this declaration
   only fixes the implicit `int` return type for the other units. */
extern char *xstrdup(const char *s);

/* kpathsea: fatal error with one printf argument (used by mp.w). */
#define FATAL1(fmt, a) \
  do { fprintf(stderr, "mpfont: fatal: "); fprintf(stderr, fmt, a); \
       fputc('\n', stderr); exit(EXIT_FAILURE); } while (0)

#endif /* MPFONT_SHIM_W2C_CONFIG_H */
