/* Link probe for libmplibcore: runs one tiny MetaPost job in library mode
 * and prints the result. Proves the core links and executes; not part of
 * the mpfont binary. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* mplib.h uses web2c types; include the config first (as lmplib.c does). */
#include "mpconfig.h"
#include <w2c/config.h>
#include "mplib.h"
#include "mplibps.h"

int main(void) {
  MP_options *opt = mp_options();
  opt->noninteractive = 1;
  opt->ini_version = 1;
  opt->command_line = NULL;
  MP mp = mp_initialize(opt);
  if (mp == NULL) {
    fprintf(stderr, "probe: mp_initialize failed\n");
    return 1;
  }
  const char *job =
      /* primitives only: ini mode has no plain.mp macros */
      /* (currentpicture and `--` are plain.mp definitions, `..` is primitive) */
      "delimiters (); charcode:=65; picture p; p:=nullpicture;"
      " addto p contour (0,0)..(100,0)..(100,100)..cycle;"
      " shipout p; end.";
  int history = mp_execute(mp, (char *)job, strlen(job));
  mp_run_data *run = mp_rundata(mp);
  int figures = 0;
  for (mp_edge_object *e = run->edges; e != NULL; e = e->next) {
    figures++;
    printf("figure charcode=%d bbox=(%g,%g)-(%g,%g)\n", e->charcode,
           e->minx, e->miny, e->maxx, e->maxy);
  }
  printf("history=%d figures=%d\n", history, figures);
  if (run->term_out.data) printf("--- term_out ---\n%s\n", run->term_out.data);
  mp_finish(mp);
  free(opt);
  return (history <= mp_warning_issued && figures == 1) ? 0 : 1;
}
