# SectorForge Test-Gap Audit

> An audit on 2026-06-07 found 88 places without any test. This file lists those that still have none. UI screenshot tests are not part of it.

The audit also found two bugs, and both are repaired and tested: `render_sector_markdown` did not escape a `|` in a name, and `parse_hex_rgb` crashed on a colour with letters of more than one byte.

Comments in the tests such as `GAP 168`, `Gap 5` or `§2c gap 1` mean the first version of this file, which Git has: a number above 100 is a line of it, a smaller one a row in the table of the area.

## 1. Summary

| Area | Open | Where its tests are |
|---|---|---|
| 2a `src/validate/validation.rs` | 0 | `tests/it/validation_tests.rs` |
| 2b `src/model/rng.rs` | 0 | inline |
| 2c Route safety: `routes.rs`, `regions.rs`, `hidden_routes.rs` | 0 | inline, and the whole chain in `tests/it/route_monotonicity.rs` |
| 2d `src/analysis`: relations, control, economy | 1 | inline, `tests/it/relations_tests.rs`, `tests/it/economy_tests.rs` |
| 2e `src/export` | 0 | inline, `tests/it/svg_export_tests.rs`, `tests/it/export_parity_tests.rs` |
| 2f `src/cli` | 2 | inline, `tests/it/cli_behavior.rs` |
| 2g `src/gen/generation`: placement, systems, world_placement | 0 | inline, `tests/it/golden_generation.rs` |
| 2h `src/loading` and serde round-trips | 2 | inline, `tests/it/loading_tests.rs`, `tests/it/invariants_tests.rs` |
| 2i `builder/src/builder`: commands and state | 0 | `builder/src/builder/state/tests.rs`, inline in `command.rs` |
| 2j `viewer/src` | 0 | inline |
| 2k `gui-core/src` | 0 | inline |

## 2. Open gaps

Type `unit` is a test beside the code, `int` one in `tests/it/`. Priority M is medium, L is low.

### 2d. `src/analysis`
| Target | type | What to assert | Pri |
|---|---|---|---|
| `derive_with_threshold` filter | unit | thresholds 3/2/1 → exact pair counts. Only the fallback has a test: no presence anywhere → all pairs | M |

### 2f. `src/cli`
| Target | type | What to assert | Pri |
|---|---|---|---|
| `diff.rs run_diff` mode-select | int | `--before` alone, mixed flags → Err "pass either --before" (78) | L |
| `briefing.rs run_briefing` | int | `--preset bogus`→Err listing valid set (78); `--preset gm`→files written | L |

### 2h. `src/loading` and serde round-trips
| Target | type | What to assert | Pri |
|---|---|---|---|
| `parse_map_theme_file` bare fallback | unit | bare `name="x"` parses (fallback branch); garbage → Err "also failed as bare theme" | L |
| `AppConfig` unknown key | unit | a key that does not exist → Err that names it (`deny_unknown_fields`) | L |

## 3. Cross-Cutting Opportunities

- **Panic-freedom** — `parse_hex_rgb` over arbitrary unicode (`\PC*`) as a proptest. `hex_rejects_bad_input` tries only fixed texts.
- **Doctests** — the examples in `src/lib.rs` are compiled but never run (`no_run`). The best candidates for examples that run: `weighted_index` (its error), `derive_stage_seed` / `stage_rng` (what the key does) and `RenderMapTheme::from_map_theme` (`..base` preservation).

## 4. Completeness Critique — areas warranting a follow-up pass

1. **`src/gen/generation/mod.rs` — the orchestration spine.** No test stops `generate_with_progress_and_cancel` halfway and expects `GenerationCancelled`, and none checks what it reports as progress. Tested are only the two ends: the exit code 130, and a cancelled random sector in the builder, which leaves no folder.
2. **`src/export/segmentum.rs` composition.** A whole composition runs only in slow tests (`#[ignore]`). The fast ones stitch two sectors that lie side by side, none two that lie one above the other.
3. **`src/analysis/briefing.rs`.** What `PublicAtlas`, `GmFullTruth` and `Inquisition` leave out has a test, what `ImperialNavy`, `RogueTrader` and `LocalGovernor` leave out has none.
4. **`gui-core` click dispatch.** Which `SectorClick` a click on the map gives (`sector_view/view.rs`: system, route, empty hex, region or subsector) has no test. Only the functions that find the hex and the system do.

(1) and (2) matter most: both are core deterministic pipelines.
