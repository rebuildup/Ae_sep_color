# sep_color reference harness: OLD kernel compiled outside After Effects.
#
# Targets:
#   all     - build the golden generator binary (build/harness)
#   golden  - regenerate verify/golden/ raw dumps + manifest.json (deterministic)
#   lib     - build build/libref_kernel.a exposing ref_render_frame (bench FFI)
#
# The old kernel is extracted VERBATIM from ref/snapshot/sep_color.cpp (a snapshot
# of the pre-migration implementation) with ref/extract.sh into
# build/snapshot_kernel.inc. See ref/README.md for the stub substitution list.

CXX ?= g++
OPT ?= -O2
# -ffp-contract=off pins the reference semantics: without it, toolchains that
# default to FMA contraction (e.g. Ubuntu 24.04 GCC targets x86-64-v3 and
# contracts `a*b+c` in C++) change the 32bpp blend rounding, so the golden
# fixtures would not reproduce across machines. See ref/README.md.
CXXFLAGS ?= $(OPT) -std=c++17 -Wall -Wextra -ffp-contract=off -I. -Ibuild

SRC := snapshot/sep_color.cpp
INC := build/snapshot_kernel.inc

# Snapshot provenance (must match ref/README.md).
KERNEL_SHA256 := c22d715786106697b711fc107e2632aa044f0777bff1d55ca4a3061bb5dc35da
BASELINE_SHA := fb2c2a05c2f74070717b181436a151eb685abe99
GENERATED_BY := sep_color ref harness (make -C ref golden)

MARKERS := \
	'^namespace Constants' \
	'^static inline A_u_char FastBlend[(]' \
	'^static inline A_u_short FastBlend16[(]' \
	'^static inline float FastBlendFloat[(]' \
	'^struct IterateRefcon' \
	'^static PF_Err IteratePix8[(]' \
	'^static PF_Err Render8Iterate[(]' \
	'^static PF_Err IteratePix16[(]' \
	'^static PF_Err Render16Iterate[(]' \
	'^static PF_Err IteratePix32[(]' \
	'^static PF_Err Render32Iterate[(]' \
	'^static PF_Err Render[(]'

.PHONY: all golden lib clean check-snapshot

all: build/harness

$(INC): extract.sh $(SRC)
	mkdir -p build
	./extract.sh $(SRC) $@ $(MARKERS)

build/snapshot_kernel.o: src/snapshot_kernel.cpp $(INC) ae_stub.h src/snapshot_kernel_entry.h
	mkdir -p build
	$(CXX) $(CXXFLAGS) -c -o $@ $<

build/golden_main.o: src/golden_main.cpp $(INC) ae_stub.h src/snapshot_kernel_entry.h kernel_abi.h
	mkdir -p build
	$(CXX) $(CXXFLAGS) \
		-DREF_BASELINE_SHA='"$(BASELINE_SHA)"' \
		-DREF_GENERATED_BY='"$(GENERATED_BY)"' \
		-c -o $@ $<

build/ref_abi.o: src/ref_abi.cpp $(INC) ae_stub.h src/snapshot_kernel_entry.h kernel_abi.h
	mkdir -p build
	$(CXX) $(CXXFLAGS) -c -o $@ $<

build/harness: build/golden_main.o build/snapshot_kernel.o
	$(CXX) $(OPT) -o $@ $^

build/libref_kernel.a: build/ref_abi.o build/snapshot_kernel.o
	rm -f $@
	ar rcs $@ $^

golden: build/harness
	mkdir -p ../verify/golden/cases
	./build/harness golden ../verify/golden $(SRC)

lib: build/libref_kernel.a

# Fail if the snapshot no longer matches its recorded provenance.
check-snapshot:
	@actual=$$(sha256sum $(SRC) | cut -d' ' -f1); \
	if [ "$$actual" != "$(KERNEL_SHA256)" ]; then \
		echo "snapshot sha256 mismatch: $$actual != $(KERNEL_SHA256)"; exit 1; \
	fi; \
	echo "snapshot ok: $$actual"

clean:
	rm -rf build
