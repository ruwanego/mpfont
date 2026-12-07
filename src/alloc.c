/* Per-instance allocation tracking for mplib (see shim/mpf_alloc.h).
 *
 * Blocks are plain malloc blocks (no header). Each arena keeps the set of its
 * live pointers in an open-addressing hash table. The arena of the current
 * thread is set around every call into mplib (glue.c). Freeing a pointer
 * that is not in the current arena (allocated untracked, e.g. by the decimal
 * math module) just frees it. mpf_arena_release frees whatever the instance
 * still holds after mp_finish.
 */
#include <stdint.h>
#include <stdio.h>
#ifdef _WIN32
#include <windows.h>
#endif
#include <stdlib.h>
#include <string.h>

/* this file implements the functions the macros point to */
#undef malloc
#undef calloc
#undef realloc
#undef free
#undef strdup
#undef fopen
#undef fclose

typedef struct mpf_arena {
  void **slots; /* NULL = empty, TOMB = deleted */
  size_t cap;   /* power of two, or 0 */
  size_t used;
  size_t tombs;
  FILE **files; /* opened by this instance and not closed yet */
  size_t nfiles, capfiles;
} mpf_arena;

#define TOMB ((void *)1)

static _Thread_local mpf_arena *current;
/* Tracked blocks and open files on this thread, all arenas (instances are used by one
   thread at a time). Tests check it returns to its start value. */
static _Thread_local long thread_live;

static size_t slot_of(const void *p, size_t cap) {
  uint64_t x = (uint64_t)(uintptr_t)p;
  x ^= x >> 33;
  x *= 0x9E3779B97F4A7C15ull;
  return (size_t)(x >> 17) & (cap - 1);
}

/* Returns 0 if the table could not grow (the pointer stays untracked). */
static int rehash(mpf_arena *a, size_t cap) {
  void **slots = calloc(cap, sizeof *slots);
  if (slots == NULL) return 0;
  for (size_t i = 0; i < a->cap; i++) {
    void *p = a->slots[i];
    if (p == NULL || p == TOMB) continue;
    size_t k = slot_of(p, cap);
    while (slots[k] != NULL) k = (k + 1) & (cap - 1);
    slots[k] = p;
  }
  free(a->slots);
  a->slots = slots;
  a->cap = cap;
  a->tombs = 0;
  return 1;
}

static void track(mpf_arena *a, void *p) {
  if ((a->used + a->tombs + 1) * 2 > a->cap) {
    size_t cap = a->cap ? a->cap : 1024;
    while ((a->used + 1) * 2 > cap / 2) cap *= 2; /* keep load <= 1/4 after */
    if (!rehash(a, cap)) return;
  }
  size_t k = slot_of(p, a->cap);
  while (a->slots[k] != NULL && a->slots[k] != TOMB) k = (k + 1) & (a->cap - 1);
  if (a->slots[k] == TOMB) a->tombs--;
  a->slots[k] = p;
  a->used++;
  thread_live++;
}

/* Returns 1 if p was tracked by a. */
static int untrack(mpf_arena *a, void *p) {
  if (a->cap == 0) return 0;
  size_t k = slot_of(p, a->cap);
  while (a->slots[k] != NULL) {
    if (a->slots[k] == p) {
      a->slots[k] = TOMB;
      a->used--;
      a->tombs++;
      thread_live--;
      return 1;
    }
    k = (k + 1) & (a->cap - 1);
  }
  return 0;
}

mpf_arena *mpf_arena_new(void) { return calloc(1, sizeof(mpf_arena)); }

/* Makes a the current arena of this thread; returns the previous one. */
mpf_arena *mpf_arena_enter(mpf_arena *a) {
  mpf_arena *prev = current;
  current = a;
  return prev;
}

void mpf_arena_leave(mpf_arena *prev) { current = prev; }

/* Frees every block the arena still tracks, then the arena. */
void mpf_arena_release(mpf_arena *a) {
  if (a == NULL) return;
  thread_live -= (long)a->used;
  for (size_t i = 0; i < a->cap; i++) {
    void *p = a->slots[i];
    if (p != NULL && p != TOMB) free(p);
  }
  free(a->slots);
  thread_live -= (long)a->nfiles;
  for (size_t i = 0; i < a->nfiles; i++) fclose(a->files[i]);
  free(a->files);
  free(a);
}

long mpf_thread_live(void) { return thread_live; }

void *mpf_malloc(size_t n) {
  void *p = malloc(n);
  if (p != NULL && current != NULL) track(current, p);
  return p;
}

void *mpf_calloc(size_t count, size_t size) {
  void *p = calloc(count, size);
  if (p != NULL && current != NULL) track(current, p);
  return p;
}

void *mpf_realloc(void *p, size_t n) {
  if (p == NULL) return mpf_malloc(n);
  int tracked = current != NULL && untrack(current, p);
  void *q = realloc(p, n);
  if (q == NULL) {
    if (tracked) track(current, p); /* p is still valid */
    return NULL;
  }
  if (tracked) track(current, q);
  return q;
}

/* For untracked code (src/untracked/): the result is never tracked, and a
   tracked p is handed over (untracked first). */
void *mpf_realloc_untracked(void *p, size_t n) {
  if (p == NULL) return malloc(n);
  int tracked = current != NULL && untrack(current, p);
  void *q = realloc(p, n);
  if (q == NULL && tracked) track(current, p); /* p is still valid */
  return q;
}

void mpf_free(void *p) {
  if (p == NULL) return;
  if (current != NULL) untrack(current, p);
  free(p);
}

/* File names from the finder are UTF-8. Windows' fopen reads them in the
   ANSI code page, so they go through _wfopen there. */
static FILE *open_utf8(const char *name, const char *mode) {
#ifdef _WIN32
  int n = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, name, -1, NULL, 0);
  wchar_t wmode[8];
  if (n > 0 && MultiByteToWideChar(CP_UTF8, 0, mode, -1, wmode, 8) > 0) {
    wchar_t *wname = malloc((size_t)n * sizeof *wname);
    if (wname != NULL) {
      MultiByteToWideChar(CP_UTF8, 0, name, -1, wname, n);
      FILE *f = _wfopen(wname, wmode);
      free(wname);
      return f;
    }
  }
#endif
  return fopen(name, mode); /* not UTF-8: as given */
}

FILE *mpf_fopen(const char *name, const char *mode) {
  FILE *f = open_utf8(name, mode);
  mpf_arena *a = current;
  if (f != NULL && a != NULL) {
    if (a->nfiles == a->capfiles) {
      size_t cap = a->capfiles ? 2 * a->capfiles : 8;
      FILE **files = realloc(a->files, cap * sizeof *files);
      if (files == NULL) return f; /* stays untracked */
      a->files = files;
      a->capfiles = cap;
    }
    a->files[a->nfiles++] = f;
    thread_live++;
  }
  return f;
}

int mpf_fclose(FILE *f) {
  mpf_arena *a = current;
  if (a != NULL) {
    for (size_t i = 0; i < a->nfiles; i++) {
      if (a->files[i] == f) {
        a->files[i] = a->files[--a->nfiles];
        thread_live--;
        break;
      }
    }
  }
  return fclose(f);
}

char *mpf_strdup(const char *s) {
  size_t n = strlen(s) + 1;
  char *d = mpf_malloc(n);
  if (d != NULL) memcpy(d, s, n);
  return d;
}
