/* mpmathdecimal.c compiled without allocation tracking (shim/mpf_alloc.h).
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
/* The cache itself comes from mp_xmalloc (tracked, in mp.c): allocate it, and
   everything else here, untracked. */
#define mp_xmalloc mpf_xmalloc_untracked
#include "mpmathdecimal.c"
#undef mp_xmalloc

void *mp_xmalloc(MP mp, size_t nmem, size_t size);

void *mpf_xmalloc_untracked(MP mp, size_t nmem, size_t size) {
  void *w = calloc(nmem, size); /* the real calloc: macros undefined above */
  /* on failure, mp_xmalloc reports "Out of memory!" and stops the job */
  return w != NULL ? w : mp_xmalloc(mp, nmem, size);
}
