/* mpfont glue: a flat C API over mplib for the Rust side.
 *
 * Rust never sees mplib's structs (MP_options, mp_edge_object, ...). It calls
 * these functions with handles, integers, doubles and strings only, so
 * upstream changes to struct layouts cannot silently break the FFI.
 *
 * Memory: strings handed to mplib must come from malloc() because mplib
 * frees them with free(); the file-finder bridge copies the Rust result into
 * a malloc'd buffer here.
 */
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>

#include "mpconfig.h"
#include <w2c/config.h>
#include "mplib.h"
#include "mplibps.h"

/* Rust file finder: writes the path to open into buf (capacity cap, no NUL
   needed) and returns its length, or returns -1 if the file is not found. */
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

/* File mode (like mpost's mpost_open_file): mplib's default opener ignores
   find_file and opens the bare name, so resolve through the finder here. */
static void *mpf_open_file(MP mp, const char *name, const char *mode,
                           int ftype) {
  if (ftype == mp_filetype_terminal) {
    return mode[0] == 'r' ? stdin : stdout;
  }
  if (ftype == mp_filetype_error) {
    return stderr;
  }
  char *path = mpf_find_file(mp, name, mode, ftype);
  if (path == NULL) return NULL;
  char realmode[3] = {mode[0], 'b', '\0'};
  FILE *f = fopen(path, realmode);
  free(path);
  return f;
}

/* btex..etex: mpfont has no TeX, so it never makes an MPX file. Like mpost,
   it uses an existing one when it is newer than the source (mpxout.w
   mpx_newer, seconds resolution); otherwise MetaPost reports "Unable to read
   mpx file". Returns 1 if the MPX file can be used. */
static int mpf_run_make_mpx(MP mp, char *origname, char *mtxname) {
  struct stat src, mpx;
  if (stat(mtxname, &mpx) != 0) return 0;
  char *path = mpf_find_file(mp, origname, "r", mp_filetype_program);
  int ok = path == NULL || stat(path, &src) != 0 || src.st_mtime < mpx.st_mtime;
  free(path);
  return ok;
}

/* ---- options ------------------------------------------------------------- */

typedef struct {
  MP_options *opt;
  mpf_userdata *u;
} mpf_opts;

void *mpf_opts_new(void) {
  mpf_opts *o = calloc(1, sizeof *o);
  if (o == NULL) return NULL;
  o->opt = mp_options();
  o->u = calloc(1, sizeof *o->u);
  if (o->opt == NULL || o->u == NULL) {
    free(o->opt);
    free(o->u);
    free(o);
    return NULL;
  }
  o->opt->userdata = o->u;
  o->opt->find_file = mpf_find_file;
  o->opt->open_file = mpf_open_file;
  o->opt->run_make_mpx = mpf_run_make_mpx;
  o->opt->math_mode = mp_math_scaled_mode; /* MetaPost's default */
  return o;
}

static char *dup_or_null(const char *s) { return s ? strdup(s) : NULL; }

/* Integer options. Returns 0 on success, -1 for an unknown key. */
int mpf_opts_set_int(void *handle, const char *key, int value) {
  MP_options *opt = ((mpf_opts *)handle)->opt;
  if (strcmp(key, "ini_version") == 0) {
    opt->ini_version = value;
  } else if (strcmp(key, "noninteractive") == 0) {
    opt->noninteractive = value; /* library mode: mplib replaces the I/O */
  } else if (strcmp(key, "halt_on_error") == 0) {
    opt->halt_on_error = value;
  } else if (strcmp(key, "file_line_error_style") == 0) {
    opt->file_line_error_style = value;
  } else if (strcmp(key, "random_seed") == 0) {
    opt->random_seed = value;
  } else if (strcmp(key, "error_line") == 0) {
    opt->error_line = value; /* mpost: texmf.cnf error_line */
  } else if (strcmp(key, "half_error_line") == 0) {
    opt->half_error_line = value;
  } else if (strcmp(key, "max_print_line") == 0) {
    opt->max_print_line = value;
  } else {
    return -1;
  }
  return 0;
}

/* String options. Returns 0 on success, -1 for an unknown key or value. */
int mpf_opts_set_str(void *handle, const char *key, const char *value) {
  MP_options *opt = ((mpf_opts *)handle)->opt;
  if (strcmp(key, "math") == 0) {
    if (strcmp(value, "scaled") == 0) opt->math_mode = mp_math_scaled_mode;
    else if (strcmp(value, "double") == 0) opt->math_mode = mp_math_double_mode;
    else if (strcmp(value, "decimal") == 0) opt->math_mode = mp_math_decimal_mode;
    else return -1;
  } else if (strcmp(key, "interaction") == 0) {
    if (strcmp(value, "batchmode") == 0) opt->interaction = mp_batch_mode;
    else if (strcmp(value, "nonstopmode") == 0) opt->interaction = mp_nonstop_mode;
    else if (strcmp(value, "scrollmode") == 0) opt->interaction = mp_scroll_mode;
    else if (strcmp(value, "errorstopmode") == 0) opt->interaction = mp_error_stop_mode;
    else return -1;
  } else if (strcmp(key, "command_line") == 0) {
    free(opt->command_line);
    opt->command_line = dup_or_null(value);
  } else if (strcmp(key, "job_name") == 0) {
    free(opt->job_name);
    opt->job_name = dup_or_null(value);
  } else if (strcmp(key, "mem_name") == 0) {
    free(opt->mem_name);
    opt->mem_name = dup_or_null(value);
  } else {
    return -1;
  }
  return 0;
}

void mpf_opts_set_finder(void *handle, mpf_find_cb find, void *ud) {
  mpf_opts *o = handle;
  o->u->find = find;
  o->u->ud = ud;
}

/* Frees an options handle that was not passed to mpf_new. */
void mpf_opts_free(void *handle) {
  mpf_opts *o = handle;
  if (o == NULL) return;
  free(o->opt->command_line);
  free(o->opt->job_name);
  free(o->opt->mem_name);
  free(o->opt);
  free(o->u);
  free(o);
}

/* Creates the instance and consumes the options handle in all cases. */
MP mpf_new(void *handle) {
  mpf_opts *o = handle;
  mpf_userdata *u = o->u;
  MP mp = mp_initialize(o->opt);
  o->u = NULL; /* now owned by the instance (freed in mpf_finish) */
  if (mp == NULL) free(u);
  free(o->opt->command_line);
  free(o->opt->job_name);
  free(o->opt->mem_name);
  free(o->opt);
  free(o);
  return mp;
}

/* ---- running --------------------------------------------------------------- */

int mpf_status(MP mp) { return mp_status(mp); }

/* File mode: run the command line given in the options (like mpost). */
int mpf_run(MP mp) { return mp_run(mp); }

/* Library mode: run MetaPost source text. */
int mpf_execute(MP mp, const char *s, size_t len) {
  return mp_execute(mp, (char *)s, len);
}

/* `-s name=value`: isstring selects string vs numeric internal. */
void mpf_set_internal(MP mp, const char *name, const char *value, int isstring) {
  mp_set_internal(mp, (char *)name, (char *)value, isstring);
}

/* Frees the instance and its userdata. Returns the final history. */
int mpf_finish(MP mp) {
  mpf_userdata *u = (mpf_userdata *)mp_userdata(mp);
  int history = mp_finish(mp);
  free(u);
  return history;
}

/* Library-mode output streams collected since the last mpf_execute. */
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

/* ---- figures (edge objects, library mode) ------------------------------ */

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
