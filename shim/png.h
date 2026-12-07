/* mpfont shim: mp.c includes <png.h> only to print library versions.
   mpfont has no PNG backend, so no libpng is linked. */
#ifndef MPFONT_SHIM_PNG_H
#define MPFONT_SHIM_PNG_H
#define PNG_LIBPNG_VER_STRING "none"
extern const char png_libpng_ver[];
#endif
