# mpfont build
#
# Run in Linux/WSL. Targets:
#   make ctangle  build a large-capacity ctangle from upstream CWEB sources
#   make tangle   CWEB sources (vendor/mplib/*.w) -> build/gen/*.c,*.h
#   make lib      build/obj-$(TARGET)/libmplibcore.a   (TARGET=linux|win)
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

# ---- compile ---------------------------------------------------------------
# TARGET=linux (native gcc) or TARGET=win (mingw-w64 cross).
TARGET  ?= linux
ifeq ($(TARGET),win)
CC      := x86_64-w64-mingw32-gcc
AR      := x86_64-w64-mingw32-ar
EXE     := .exe
else ifeq ($(TARGET),linux)
CC      := gcc
AR      := ar
EXE     :=
else
$(error TARGET must be linux or win)
endif

OBJ      := build/obj-$(TARGET)
CPPFLAGS := -Ishim -I$(GEN) -I$(VENDOR)
CFLAGS   ?= -O2 -std=gnu11

# mplib core (tangled) + mputil (plain C in vendor/) + mpfont stubs
CORE_OBJS := $(WEBS:%=$(OBJ)/%.o)
UTIL_SRCS := avl.c decNumber.c decContext.c
UTIL_OBJS := $(UTIL_SRCS:%.c=$(OBJ)/%.o)
STUB_OBJS := $(OBJ)/stubs.o
LIB       := $(OBJ)/libmplibcore.a

.PHONY: all ctangle tangle lib clean

all: lib

lib: $(LIB)

$(LIB): $(CORE_OBJS) $(UTIL_OBJS) $(STUB_OBJS)
	rm -f $@
	$(AR) rcs $@ $^

$(CORE_OBJS): $(OBJ)/%.o: $(GEN)/%.stamp shim/w2c/config.h shim/png.h shim/zlib.h | $(OBJ)
	$(CC) $(CPPFLAGS) $(CFLAGS) -c $(GEN)/$*.c -o $@

$(UTIL_OBJS): $(OBJ)/%.o: $(VENDOR)/%.c | $(OBJ)
	$(CC) $(CPPFLAGS) $(CFLAGS) -c $< -o $@

$(OBJ)/stubs.o: src/stubs.c $(STAMPS) | $(OBJ)
	$(CC) $(CPPFLAGS) $(CFLAGS) -c $< -o $@

$(OBJ):
	mkdir -p $@

# Link probe: one MetaPost job through the library (no plain.mp needed).
PROBE := $(OBJ)/linkprobe$(EXE)
.PHONY: probe
probe: $(PROBE)
$(PROBE): src/linkprobe.c $(LIB)
	$(CC) $(CPPFLAGS) $(CFLAGS) $< $(LIB) -lm -o $@
ifeq ($(TARGET),win)
probe: LDFLAGS += -static
$(PROBE): CFLAGS += -static
endif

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
