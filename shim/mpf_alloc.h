/* Forced into every mplib C file (build.rs: -include). mplib frees only part
 * of what an instance allocates (macro and variable nodes stay allocated
 * after mp_finish), so each instance's allocations are tracked and the rest
 * is freed when the instance ends (src/alloc.c, src/glue.c).
 *
 * Object-like macros, so `malloc` and `free` passed as values (the
 * allocator pointers given to avl_create) are tracked too: mplib never
 * destroys some of its AVL trees. Blocks are plain malloc blocks: freeing an
 * untracked block through mpf_free just frees it (src/alloc.c).
 *
 * fopen/fclose are tracked the same way: in library mode mplib never closes
 * the preloaded mem file (mp.w: the close_file call is commented out).
 */
#ifndef MPF_ALLOC_H
#define MPF_ALLOC_H

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

void *mpf_malloc(size_t n);
void *mpf_calloc(size_t count, size_t size);
void *mpf_realloc(void *p, size_t n);
void mpf_free(void *p);
void *mpf_realloc_untracked(void *p, size_t n);
char *mpf_strdup(const char *s);
FILE *mpf_fopen(const char *name, const char *mode);
int mpf_fclose(FILE *f);

#define malloc mpf_malloc
#define calloc mpf_calloc
#define realloc mpf_realloc
#define free mpf_free
#define strdup mpf_strdup
#define fopen mpf_fopen
#define fclose mpf_fclose

#endif
