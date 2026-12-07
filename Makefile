# mpfont build
#
# Run in Linux/WSL. Targets:
#   make ctangle  build a large-capacity ctangle from upstream CWEB sources
#   make tangle   CWEB sources (vendor/mplib/*.w) -> build/gen/*.c,*.h
#
# Variables:
#   CWEB_SRC  checkout of https://github.com/ascherer/cweb (tag 2025-07-27)
#   CTANGLE   ctangle to use (default: the one built by `make ctangle`)

CWEB_SRC ?= $(HOME)/src/cweb
CWEB_BIN := build/cweb
# GNU make predefines CTANGLE=ctangle, so `?=` would never apply.
ifeq ($(origin CTANGLE),default)
CTANGLE  := $(CURDIR)/$(CWEB_BIN)/ctangle
endif

VENDOR  := vendor/mplib
GEN     := build/gen

# CWEB units needed by mpfont: library core, double + decimal math,
# PostScript/edge-object export (psout), SVG backend (linked by mp.c), TFM input.
WEBS    := mp mpmath mpmathdouble mpmathdecimal mpstrings psout svgout tfmin

STAMPS  := $(WEBS:%=$(GEN)/%.stamp)

.PHONY: all ctangle tangle clean

all: tangle

# Stock CWEB tables are too small for mp.w (1.2 MB). Raise them to TeX Live's
# values (texk/web2c/cwebdir/{comm,ctang}-w2c.ch) by patching the pre-tangled C
# that upstream ships. max_texts/max_sections/max_names must stay < 10240.
CWEB_DEFS := \
	-e 's/^\#define max_file_name_length .*/\#define max_file_name_length 1024/' \
	-e 's/^\#define buf_size .*/\#define buf_size 1000/' \
	-e 's/^\#define max_bytes .*/\#define max_bytes 1000000/' \
	-e 's/^\#define max_names .*/\#define max_names 10239/' \
	-e 's/^\#define max_sections .*/\#define max_sections 10239/' \
	-e 's/^\#define max_texts .*/\#define max_texts 10239/' \
	-e 's/^\#define max_toks .*/\#define max_toks 1000000/' \
	-e 's/^\#define hash_size .*/\#define hash_size 8501/'

ctangle: $(CWEB_BIN)/ctangle

$(CWEB_BIN)/ctangle: $(CWEB_SRC)/ctangle.c $(CWEB_SRC)/common.c $(CWEB_SRC)/common.h
	mkdir -p $(CWEB_BIN)
	for f in ctangle.c common.c common.h; do sed $(CWEB_DEFS) "$(CWEB_SRC)/$$f" > $(CWEB_BIN)/$$f; done
	cd $(CWEB_BIN) && cc -O2 -o ctangle ctangle.c common.c

tangle: $(STAMPS)

$(STAMPS): | $(if $(filter $(CURDIR)/$(CWEB_BIN)/ctangle,$(CTANGLE)),$(CWEB_BIN)/ctangle)

# Each .w writes its .c plus one or more headers (@(file@>), so track it with a stamp.
# Paths are relative to $(GEN): CWEB rejects long file names (absolute WSL paths hit it).
$(GEN)/%.stamp: $(VENDOR)/%.w | $(GEN)
	cd $(GEN) && CWEBINPUTS=../../$(VENDOR) "$(CTANGLE)" -bhp ../../$< - $*.c
	@touch $@

$(GEN):
	mkdir -p $@

clean:
	rm -rf build
