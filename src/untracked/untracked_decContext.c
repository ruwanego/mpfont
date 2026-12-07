/* decContext.c compiled without allocation tracking (shim/mpf_alloc.h).
 * mpmathdecimal keeps a process-wide cache (static decNumber **factorials)
 * that must outlive any one instance, so these files allocate untracked.
 * They still free through mpf_free and resize through
 * mpf_realloc_untracked: they also free blocks that tracked code allocated
 * (e.g. the math state from mp_xmalloc), which must leave the arena first. */
#undef malloc
#undef calloc
#undef strdup
#undef fopen
#undef fclose
#undef realloc
#define realloc mpf_realloc_untracked
/* free stays mpf_free */
#include "decContext.c"
