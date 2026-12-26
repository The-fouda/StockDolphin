// C interface of the Rust engine; see engine/src/wasm.rs for the byte layouts.
// It holds ONE global search: make every call from the same serial queue (Engine.swift does).
#include <stdint.h>
#include <stddef.h>

/// 1024 bytes to write a position to.
uint8_t *_Nonnull input(void) __attribute__((swift_name("engine_input()")));
/// 0 = ok, else the position is rejected and nothing is loaded.
int32_t load(size_t len, uint32_t seed) __attribute__((swift_name("engine_load(_:_:)")));
/// Runs n more simulations.
void think(uint32_t n) __attribute__((swift_name("engine_think(_:)")));
/// Number of rows, then sims, wins, util, points; then per move: code, sims, wins, util, points.
const double *_Nonnull results(void) __attribute__((swift_name("engine_results()")));
