/* mpfont shim: mp.c includes <zlib.h> only to print library versions.
   mpfont uses no compression, so no zlib is linked. */
#ifndef MPFONT_SHIM_ZLIB_H
#define MPFONT_SHIM_ZLIB_H
#define ZLIB_VERSION "none"
extern const char *zlibVersion(void);
#endif
