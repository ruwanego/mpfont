/* mpfont glue: a flat C API over mplib for the Rust side.
 *
 * Rust never sees mplib's structs (MP_options, mp_edge_object, ...). It calls
 * these functions with handles, integers, doubles and strings only, so
 * upstream changes to struct layouts cannot silently break the FFI.
 *
 * Memory: strings returned by mplib callbacks must come from malloc() because
 * mplib frees them with free(); the file-finder bridge copies the Rust result
 * into a malloc'd buffer here.
 */
#include <stdlib.h>
#include <string.h>

#include "mpconfig.h"
#include <w2c/config.h>
#include "mplib.h"
#include "mplibps.h"

/* Rust file finder: writes a NUL-terminated path into buf (capacity cap) and
   returns its length, or returns -1 if the file is not found. */
typedef long (*mpf_find_cb)(void *ud, const char *name, const char *mode,
                            int ftype, char *buf, size_t cap);

typedef struct {
  mpf_find_cb find;
  void *ud;
} mpf_userdata;

#define MPF_PATH_CAP 4096

static char *mpf_find_file(MP mp, const char *name, const char *mode,
                           int ftype) {
  mpf_userdata *u = (mpf_userdata *)mp_userdata(mp);
  if (u == NULL || u->find == NULL) {
    return strdup(name);
  }
  char *buf = malloc(MPF_PATH_CAP);
  if (buf == NULL) return NULL;
  long n = u->find(u->ud, name, mode, ftype, buf, MPF_PATH_CAP);
  if (n < 0 || (size_t)n >= MPF_PATH_CAP) {
    free(buf);
    return NULL;
  }
  buf[n] = '\0';
  return buf;
}

/* math: "scaled", "double" or "decimal". Returns NULL on bad math name or
   if mplib cannot initialize. */
MP mpf_new(const char *math, int ini_version, mpf_find_cb find, void *ud) {
  int mode;
  if (strcmp(math, "scaled") == 0) {
    mode = mp_math_scaled_mode;
  } else if (strcmp(math, "double") == 0) {
    mode = mp_math_double_mode;
  } else if (strcmp(math, "decimal") == 0) {
    mode = mp_math_decimal_mode;
  } else {
    return NULL;
  }
  MP_options *opt = mp_options();
  if (opt == NULL) return NULL;
  mpf_userdata *u = malloc(sizeof *u);
  if (u == NULL) {
    free(opt);
    return NULL;
  }
  u->find = find;
  u->ud = ud;
  opt->userdata = u;
  opt->noninteractive = 1;
  opt->ini_version = ini_version;
  opt->math_mode = mode;
  opt->find_file = mpf_find_file;
  MP mp = mp_initialize(opt);
  free(opt);
  if (mp == NULL) free(u);
  return mp;
}

int mpf_execute(MP mp, const char *s, size_t len) {
  return mp_execute(mp, (char *)s, len);
}

/* Frees the instance and its userdata. Returns the final history. */
int mpf_finish(MP mp) {
  mpf_userdata *u = (mpf_userdata *)mp_userdata(mp);
  int history = mp_finish(mp);
  free(u);
  return history;
}

/* Output streams collected since the last mpf_execute (library mode). */
const char *mpf_term_out(MP mp, size_t *len) {
  mp_run_data *run = mp_rundata(mp);
  *len = run->term_out.data ? run->term_out.used : 0; /* size = capacity */
  return run->term_out.data;
}

const char *mpf_error_out(MP mp, size_t *len) {
  mp_run_data *run = mp_rundata(mp);
  *len = run->error_out.data ? run->error_out.used : 0;
  return run->error_out.data;
}

/* ---- figures (edge objects) -------------------------------------------- */

void *mpf_first_figure(MP mp) { return mp_rundata(mp)->edges; }

void *mpf_figure_next(void *fig) { return ((mp_edge_object *)fig)->next; }

int mpf_figure_charcode(void *fig) { return ((mp_edge_object *)fig)->charcode; }

/* out[0..4] = minx, miny, maxx, maxy */
void mpf_figure_bbox(void *fig, double *out) {
  mp_edge_object *e = fig;
  out[0] = e->minx;
  out[1] = e->miny;
  out[2] = e->maxx;
  out[3] = e->maxy;
}

/* out[0..4] = width, height, depth, italic correction (charwd/ht/dp/ic) */
void mpf_figure_metrics(void *fig, double *out) {
  mp_edge_object *e = fig;
  out[0] = e->width;
  out[1] = e->height;
  out[2] = e->depth;
  out[3] = e->ital_corr;
}
