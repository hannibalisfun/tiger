# CK3 1.21 port and workspace runner

This branch starts from pharaox's `adapt/ck3-1.20.1.1` at `9f61d918`. The workspace validates against CK3 1.21.1 using its vanilla schemas and engine scripting exports. The port is partial.

| Area | Checks |
| --- | --- |
| Men-at-arms prices | Purchase and upkeep require a static number. For example, `gold = elite_price` works with `elite_price = 37.5`. A brace-delimited formula at the cost site or in the named definition produces an error. For named formulas, Tiger reports both locations. |
| Districts and buildings | District and holding definitions, building needs and modifiers, scoped construction, assets, and province history across dates and load layers. |
| Terrain modifiers | Tiger checks the 32 generated land-terrain formats in the CK3 1.21.1 engine export and their allowed recipients. Geographical regions with `generate_prosperity_modifiers = yes` also generate the two prosperity formats. |
| Trade and roads | Goods, categories, county potential goods, toll levels, trader tasks, goods graphics, roads, and road modifiers. Script checks cover market and route operations, monopolies, typed iterator filters, and scope transitions. |
| Variable maps | Scoped, global, and local storage, key and value lookups, iterators, duration, and quoted macro arguments. Local maps track writes and clears in the call context. Persistent maps combine known write types and leave dynamic writes unconstrained. |
| GUI data types | The five 1.21 engine exports supply types, functions, promotes and argument counts. Literal database getters resolve through the load order. Known province and character arguments on building and district methods are type-checked. |
| Flag conversion | `flag-conversion` reports a flag-valued variable copied through `save_scope_value_as`. It points to the copy and the source of the type evidence or a later flag comparison on the saved result. |
| Persistent variable types | Tiger checks `var:` and `global_var:` reads after collecting writes, including expanded macros and variable copies. Incompatible writes produce one `scopes` warning with both locations. A bare setter writes boolean `yes`. A direct `always = no` in an effect's limit excludes writes in that branch from type inference. |
| Character modifier reads | A `scopes` finding points to the `modifier_value` read in a named script value and lists the incompatible call paths. Numeric effect arguments use the effect's receiver type, including when a variable supplies the object. A proven mismatch with an effect or engine-supplied scope is an error. A mismatch inferred from script is a warning. |
| Scripted GUI roots | CK3 definitions can omit `scope`. Tiger checks the root supplied by resolvable GUI calls such as `GuiScope.SetRoot(GetPlayer.MakeScope)`, including calls expanded from data-binding macros. |
| Title-based confederations | Checks member and leader titles, war-joining triggers, per-title cohesion values and the six character modifier recipients at each cohesion level. GUI bindings distinguish a confederation from its type and check title arguments. |
| Optional variables | `optional-variable` traces reads through scripted effects, scripted triggers and script values. It points to the call that can reach an unguarded read and to the read itself. |
| On-action conflicts | `on-action-conflict` warns when a named hook has competing `effect` or `trigger` blocks. Each warning labels the ignored block and the winning block at their source lines. |
| Earlier cases | District construction scope and complete `trigger_else_if` chains. The inherited faith and rite loaders resolve PoD's hunter faiths. |

### CK3 1.21.1

The shared runner checks the six new effects, the district and treasury predicates, and the new trade links against the vanilla engine's `script_docs` export. `trade_market_owner` returns a character, `trade_market_capital` returns a barony title, and `county_trade_post_province` returns a province. Both toll checks accept an omitted `toll_level`.

Geographical regions reference named county and province modifiers. Faith history maps a saint's burial province to a historical character ID. Decisions accept `cooldown_on_execute` and `add_decision_cooldown` resolves the target decision. The patch fixtures also cover government trade rules, the new modifier use areas, subject-contract notification keys, multiline breakdown localization and game concepts in rite descriptions.

The game handles character-leave callback dispatch, founder conversion and initial saint charges at runtime. Tiger resolves the trade-league membership scripted effect and household district flags from the effective game and mod files.

## Build and run

Run commands from the Tiger repository root. The runner requires Python 3.11 or newer and accepts a CK3 install root containing `game`, `clausewitz`, `jomini`, and the launcher version file. The local Windows build helper uses Cargo on PATH or the portable compiler and locked dependency cache prepared under the workspace's `tmp/Tiger-CK3-build-tools`.

```powershell
.\workspace\build.ps1
$game = 'H:/SteamLibrary/steamapps/common/Crusader Kings III'
py -3 workspace/run.py --game $game --mod '../Camp-Pressure-PoD' --parent '../POD Reference'
```

On other machines with Rust installed, build with `cargo build --locked --release -p ck3-tiger --bin ck3-tiger`. The runner finds that release binary by default. Use `--tiger PATH` to select another build of this port. The `build-info` command prints the embedded revision and target rules. Runner JSON also records the binary SHA-256, which distinguishes locally modified builds made at the same commit.

For **base PoD**, pass the working PoD tree as `--mod`. For a **submod or drop-in**, pass its directory as `--mod` and specify each `--parent` in ascending load order. Use the actual sibling combination you intend to support. The runner loads each tree's `descriptor.mod` with its replacement paths. For a bare drop-in directory it creates a temporary descriptor. English localization and Tiger's PoD checks run in each configuration.

When no parent is supplied, the runner warns on a Princes of Darkness descriptor dependency or an event using `content_source = dlc_POD` unless the mod defines `dlc_POD` itself. This advisory appears on stderr and in JSON `metadata.warnings`. It leaves the requested load order and exit status rules unchanged. Overlays without either signal still need an explicit parent.

```powershell
py -3 workspace/run.py --game $game --mod '../Camp-Pressure-PoD' --parent '../POD Reference' --parent '../Splat-Contracts-PoD' --parent '../Patron-Offices-PoD' --parent '../PoD-Silver-Pack-Landless' --json
```

Exit **0** means the result has no findings at the selected severity, **1** means findings reached the threshold, and **2** means validation could not complete. The default threshold is `warning`. Use `--json` for Tiger's diagnostic keys, source locations, caller chains, and run metadata. The regular single-mod run uses parallel validation. `--deterministic` selects fixed hash seeds and a single validation thread.

## Find a definition and its callers

Pass an identifier to the same load order used for validation. Names match exactly, with CK3's numeric event IDs treating `tiger.1` and `tiger.0001` as the same event. This example finds the combat effect that selects the next actor in the working combat integration.

```powershell
py -3 workspace/run.py --game $game --mod '../POD-Combat-Integration/devpod' --lookup pod_combat_select_next_actor_effect
```

Add `--json` for `lookup.definitions` and `lookup.callers`. Definitions include the source layer, relative path, line, kind, status and macro parameters. Tiger marks the active definition as `effective`, additive fragments such as on-actions as `contribution`, and displaced definitions as `shadowed`. The reason distinguishes an overwritten key, a file with the same path in a higher layer, and a descriptor's `replace_path`.

Tiger retains shadow history for scripted effects, scripted triggers, script values, events, on-actions, traits, and the common item database. Other specialized registries can provide their retained keys. Caller rows identify references that Tiger resolved during validation, including macro invocation locations when expanded. Dynamically assembled identifiers that Tiger cannot resolve and engine-only calls can have no caller row. An empty caller list alone cannot establish that a symbol is unused.

The same lookup shows what can fire an active on-action.

```powershell
py -3 workspace/run.py --game $game --mod '../POD Reference' --lookup POD_on_death
py -3 workspace/run.py --game $game --mod '../POD Reference' --lookup tremere_council_events
```

`lookup.reachability.engine_paths` gives one shortest path per reachable engine hook, starting from the names marked `From Code: Yes` in the CK3 1.21.1 export. Each step identifies its registration or dispatch, file, line and load layer. Tiger follows `on_actions`, positive-weight `random_on_action` entries, `first_valid_on_action`, `fallback`, and explicit `trigger_event` calls from the effective script. Masked files and displaced effect blocks contribute no firing paths.

`script_calls` shows each validated explicit dispatch that leads to the queried hook, including the enclosing caller where known. A status of `script caller` means an explicit call was found and the caller's own execution is unproven. `no known firing path` means Tiger could establish neither an engine route nor an external script dispatch. Dynamic names, unexpanded macros and other game-system callbacks can supply additional paths. Runtime trigger conditions and random selections determine whether a wired hook actually fires.

Each run includes `metadata.input_revisions` in load order, with the input path, containing Git repository, full HEAD revision and dirty state. For a nested mod such as `devpod`, dirty state covers tracked changes and non-ignored untracked files under that mod directory. A non-Git game install has a launcher version and null Git fields. A Git-ignored input may have an enclosing revision and unknown dirty state. In lookup mode exit **0** means Tiger indexed an active definition or contribution, **1** means the identifier is absent or fully shadowed, and **2** indicates a runner or Tiger failure.

## Find callers affected by a Git diff

Use `--impact REV` to compare a commit with the current working tree of the primary mod. Omitting REV uses HEAD. The comparison includes staged and unstaged changes and non-ignored untracked files. For a mod nested in a larger repository, the diff is limited to its mod directory.

```powershell
py -3 workspace/run.py --game $game --mod '../POD-Combat-Integration/devpod' --impact HEAD --json
```

To inspect a changed parent while validating a submod, supply the usual load order and select the parent's label. Here `parent-0` refers to the first `--parent` argument.

```powershell
py -3 workspace/run.py --game $game --parent '../POD Reference' --mod '../Camp-Pressure-PoD' --impact HEAD --impact-layer parent-0 --json
```

The runner parses both sides of the changed script files with Tiger, then collects direct caller sites for all changed symbols during one full validation. It also checks the selected Git input for changes during that run. Normal diagnostics stay in `reports`, with the usual filters and `--fail-on` exit status. Use `--show-parents` to include parent diagnostics. The impact report can still identify callers in parent files with the default filters.

`impact.base` is the resolved commit. Each row in `impact.symbols` includes the changed source occurrences, the current definitions, and direct caller sites with available macro invocation locations. `changed` identifies an edit to an effective definition or additive contribution. `unchanged` identifies an edit confined to a shadowed copy. File additions and deletions account for lower copies at the same path. `removed` means the definition has disappeared. `possible` flags a surviving definition whose old binding is uncertain. `unresolved` means Tiger could not match a changed occurrence to a loaded definition. Look at `unresolved_callers` for surviving references that can no longer resolve.

Coverage includes scripted effects, triggers, values, on-actions, traits, events and supported top-level database definitions such as decisions, buildings and districts. `impact.skipped` identifies changed paths or declarations outside that coverage, including localization, GUI files and malformed script. Caller counts describe direct script references visible to Tiger. Engine callbacks and unexpanded macros can have additional callers.

## Compare revisions

Pass an unmodified checkout or overlay of the primary mod as `--baseline`. Put the changed version in `--mod`. Both runs use the same game, ordered parents, and deterministic validation. The comparison includes loaded parent reports so a changed definition can surface an error in an unchanged caller. Use `--show-vanilla` when vanilla callers also need checking.

```powershell
py -3 workspace/run.py --game $game --parent '../POD Reference' --baseline 'C:/work/original-overlay' --mod 'C:/work/edited-overlay' --cache-dir target/workspace-baselines --json
```

Add `--mod-only` to keep findings with a primary location in the candidate mod. This filters both sides before comparison and applies to the exit status. Use the default comparison when checking for broken callers in parents. In that mode, `metadata.show_parents` is true even when you omit `--show-parents`.

The result contains added diagnostics and a count of removed ones. Matching uses severity, confidence, key, message and detail, source layer, relative path, source line text, and caller chain, preserving the number of occurrences. A simple line-number shift matches the original finding. Copying a parent file into an overlay preserves matches for unchanged caller lines at the same relative path. The primary location and related definitions still distinguish layers. All scope diagnostic categories participate. The deterministic mode builds on pharaox's experiments with validation order. [Upstream reproducibility issue](https://github.com/amtep/tiger/issues/325)

Caching is opt-in. The baseline key includes the binary and rules, game version, load order, input paths, repository revisions when available, and a file inventory of the game, shared engine data, parents and baseline. The default inventory compares names, sizes and timestamps. For archives or tools that preserve metadata while rewriting bytes, use `--cache-check content` to hash file contents as well, or `--refresh-baseline` after the refresh. Content mode reads the entire input set. Place the cache outside the mod and game trees.

## Verify this port

```powershell
py -3 -B workspace/tests/first_pass.py --workspace .. --game $game --tiger target/release/ck3-tiger.exe
py -3 -B workspace/tests/port_passes.py --workspace .. --game $game --tiger target/release/ck3-tiger.exe
py -3 -B workspace/tests/crafting_scope.py --game $game --tiger target/release/ck3-tiger.exe
py -3 -B workspace/tests/on_action_conflicts.py --workspace .. --game $game --tiger target/release/ck3-tiger.exe
py -3 -B workspace/tests/optional_variables.py --workspace .. --game $game --tiger target/release/ck3-tiger.exe
py -3 -B workspace/tests/test_optional_variables.py
py -3 -B workspace/tests/test_variable_types.py
py -3 -B workspace/tests/test_runner.py
py -3 -B workspace/tests/test_lookup.py
py -3 -B workspace/tests/test_impact.py
py -3 -B workspace/tests/combat_impact.py --workspace .. --game $game --tiger target/release/ck3-tiger.exe
cargo test --locked -p tiger-lib
```

The live acceptance command checks the exact five fixture diagnostics and their source lines, seven optional Silver Pack references with Camp Pressure and PoD alone, and zero warnings or errors with all three siblings. The fixture also exercises the valid district and trigger forms. The runner tests use a temporary game fixture to exercise baseline reuse, invalidation, and failure handling. These checks require no changes to the installed game, the reference snapshots, or the mods under test.

To rerun one area, add `--pass districts`, `--pass trade`, `--pass maps`, `--pass gui`, `--pass flags`, `--pass succession`, `--pass maa`, `--pass modifier-value`, `--pass scope-lists`, `--pass scripted-gui`, `--pass confederations`, `--pass terrain`, `--pass modifier-scale`, `--pass perk-tree`, or `--pass 1.21.1` to `port_passes.py`. The fixtures use the public runner and PoD as a parent. Each expected error has a source marker, diagnostic key and message check. Any additional warning or error fails the pass.

The combat fixture checks flag values reached through a saved object, a chain of variables, a guarded read and an expanded macro. A direct `set_variable` copy preserves the flag, including `value = scope:candidate_slot.var:combat_team`. Saving a literal such as `flag:player` or a numeric script value also passes. The diagnostic requires local evidence from a write, a guard or a later flag comparison. Across opaque calls and uncertain branches, a conversion can remain undetected.

The Asakku fixture calls the same raw `var:asakku_depth` reader from two paths. The caller inside `if = { limit = { has_variable = asakku_depth } ... }` passes. Adding a call outside the branch produces one warning with both source lines. PoD's `POD_asakku_depth` value can be used directly when an absent depth should count as zero.

The runner declares `asakku_depth` in Tiger's `optional_variables` configuration, so the check still applies when an overlay replaces that accessor. Pass `--optional-variable NAME` for each additional scoped variable to check. The selected names appear in JSON metadata and in the baseline cache key. A positive `has_variable` or `exists = var:name` guard, or an earlier unconditional `set_variable`, establishes presence on the current object. A possible removal invalidates that proof. Tiger treats an intervening parameterized effect as a possible removal. The check follows resolved calls and requires evidence that the guard and read use the same object.

The on-action check follows Tiger's effective file order and selects the `effect` and `trigger` independently. Across declarations, the last declaration containing that field wins. Each displaced block points to the final winner. The acceptance cases check both source labels and lines across a parent and primary mod, a repeated field in one declaration, and a clean child appended through `on_actions`. They also cover a parent file masked by the same path in the primary mod.

Road definitions are checked against province IDs. Binary spline geometry requires a separate check. For `has_trade_good_type` the export declares a trade-good receiver and describes a trade route. Neither local source tree contains a resolving call, so Tiger uses the declared receiver. GUI arguments that the engine exports only as `Arg0`, `Arg1`, and so on retain unknown types unless a verified signature is available.

### Reference-file checks on 1.21.0.3

These runs copied the named reference files into a temporary primary mod at their original relative paths. Vanilla probes used the installed game alone. PoD probes also loaded PoD as the parent.

| Primary files | Shared runner result |
| --- | --- |
| The ten shipped definitions under `common/trade`, `common/trade_tasks`, `common/trade_goods_graphics` and `common/roads` | Zero warnings or errors. |
| PoD `POD_grand_city_effects.txt` | 21 warnings or errors before the map and prosperity changes, zero after. |
| Vanilla `gui/window_trade_good.gui` | 28 data-function warnings or errors before the GUI refresh, zero after. |
| PoD `00_PoD_regular_districts.txt` and the Grand City primary-building and holding-district files | Two missing references to `district_civic`, both in the regular districts file. |
| All 85 vanilla building files, 11 district files and one holdings file | Zero unknown fields or tokens. The 604 remaining warnings and errors cover modifier use areas, tooltip complexity, asset or format references, scopes, and duplicate fields. |
