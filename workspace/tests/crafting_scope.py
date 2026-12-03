"""Check character modifier reads in artifact evaluations through the public CK3 runner."""

import argparse
from itertools import product
from pathlib import Path
import tempfile

from first_pass import location, run
from test_lookup import script


VALUES = "common/script_values/tiger_crafting_scope.txt"
EFFECTS = "common/scripted_effects/tiger_crafting_scope.txt"
HOOK = "common/on_action/tiger_crafting_scope.txt"
GUI = "common/scripted_guis/tiger_crafting_scope.txt"


def fixture(mod):
    values, effects, calls = [], [], []
    expected = {}

    def value(name, receiver="this"):
        values.extend([f"{name} = {{", "\tvalue = 1",
                       f'\tadd = "{receiver}.modifier_value(stress_gain_mult)"', "}"])
        return len(values) - 1

    variants = [(macro, optional, switch, wrapped, "scope:tiger_artifact")
                for macro, optional, switch, wrapped in product((False, True), repeat=4)]
    variants.append((True, True, True, True, "var:tiger_dummy_artifact"))
    for macro, optional, switch, wrapped, artifact in variants:
        variant = "_".join(("macro" if macro else "literal", "optional" if optional else "equals",
                            "switch" if switch else "direct", "block" if wrapped else "bare"))
        if artifact.startswith("var:"):
            variant += "_variable"
        name = "tiger_value_" + variant
        anchor = value(name)
        target = "$A$" if macro else "scope:tiger_artifact"
        operator = "?=" if optional else "="
        amount = f"{{ value = {name} }}" if wrapped else name
        args = []
        if macro:
            args.append(f"A = {artifact}")
        if switch:
            args.append("FLAG = scope:tiger_choice")
        effects.append(f"tiger_forge_{variant} = {{")
        if switch:
            effects.extend(["\tswitch = {", "\t\ttrigger = $FLAG$", "\t\tflag:forge = {"])
        indent = "\t\t\t" if switch else "\t"
        effects.extend([f"{indent}{target} {operator} {{", f"{indent}\tset_max_durability = {amount}"])
        expected[anchor] = (name, {(EFFECTS, len(effects))})
        effects.append(indent + "}")
        if switch:
            effects.extend(["\t\t}", "\t}"])
        effects.append("}")
        argument = "{ " + " ".join(args) + " }" if args else "yes"
        calls.append(f"\t\ttiger_forge_{variant} = {argument}")

    # Two distinct evaluations of the same bad read must remain visible in one diagnostic.
    name = "tiger_repeated_power"
    anchor = value(name)
    effects.extend(["tiger_double_forge = {", "\tscope:tiger_artifact = {",
                    f"\t\tset_max_durability = {name}"])
    first = len(effects)
    effects.extend([f"\t\tset_max_durability = {{ value = {name} }}", "\t}", "}"])
    expected[anchor] = (name, {(EFFECTS, first), (EFFECTS, first + 1)})
    calls.append("\t\ttiger_double_forge = yes")

    # PoD reads the value in a scope-neutral effect, before the artifact-only effect.
    name = "tiger_power_before_recalculate"
    anchor = value(name)
    effects.extend(["tiger_recalculate = { set_max_durability = 10 }",
                    "tiger_add_power = {",
                    f"\tchange_variable = {{ name = tiger_power add = {name} }}",
                    "\ttiger_recalculate = yes", "}"])
    power_witnesses = {(EFFECTS, len(effects) - 2)}
    expected[anchor] = (name, power_witnesses)
    calls.extend(["\t\tscope:tiger_artifact = { tiger_add_power = yes } # first power caller",
                  "\t\tscope:tiger_artifact = { tiger_add_power = yes } # second power caller"])

    value("tiger_crafter_bonus", "scope:tiger_crafter")
    calls.append("\t\tscope:tiger_artifact = { set_max_durability = tiger_crafter_bonus }")
    saved = "tiger_wrong_saved_modifier"
    saved_witnesses = set()
    expected[value(saved, "scope:tiger_artifact")] = (saved, saved_witnesses)
    calls.append(f"\t\tadd_prestige = {saved}")
    # A correctly typed caller can share a value with an erroneous artifact caller.
    calls.append("\t\tadd_prestige = tiger_repeated_power")
    script(mod, VALUES, "\n".join(values) + "\n")
    script(mod, EFFECTS, "\n".join(effects) + "\n")
    hook = [
        "on_death = { on_actions = { tiger_test_forging } }",
        "tiger_test_forging = {", "\teffect = {",
        "\t\tsave_scope_as = tiger_crafter",
        "\t\trandom_character_artifact = { save_scope_as = tiger_artifact }",
        "\t\tset_variable = { name = tiger_dummy_artifact value = scope:tiger_artifact }",
        "\t\tsave_scope_value_as = { name = tiger_choice value = flag:forge }",
        *calls, "\t}", "}", "",
    ]
    power_witnesses.update((HOOK, n) for n, line in enumerate(hook, 1) if "power caller" in line)
    saved_witnesses.update((HOOK, n) for n, line in enumerate(hook, 1) if saved in line)
    script(mod, HOOK, "\n".join(hook))
    # An invalid effect on an explicitly declared character must not retype its operand.
    script(mod, GUI, "tiger_bad_effect = {\n\tscope = character\n"
           "\teffect = { set_max_durability = tiger_repeated_power }\n}\n")
    return expected


def check(reports, expected):
    problems = []
    remaining = expected.copy()
    bad_effect = 0
    for row in reports:
        first, *related = row["locations"]
        if (location(first) == ("MOD", GUI) and first["linenr"] == 3 and row["key"] == "scopes"
                and "set_max_durability" in row["message"] and "character" in row["message"]):
            bad_effect += 1
            continue
        entry = remaining.pop(first["linenr"], None) if location(first) == ("MOD", VALUES) else None
        if entry is None:
            problems.append(f'{row["key"]} {first["path"]}:{first["linenr"]}: {row["message"]}')
            continue
        name, witnesses = entry
        terms = ("modifier_value", "character", "artifact", name)
        if row["key"] != "scopes" or not all(term in row["message"] for term in terms):
            problems.append(f'{name}: {row["key"]}: {row["message"]}')
        if name.startswith("tiger_value_") and row["severity"] != "error":
            problems.append(f'{name}: artifact-only numeric effect reported as {row["severity"]}')
        found = {(location(p)[1], p["linenr"]) for p in related if p["from"] == "MOD"}
        if not witnesses <= found:
            problems.append(f"{name}: missing caller lines {sorted(witnesses - found)}")
        if any("add_prestige = tiger_repeated_power" in (p["line"] or "") or location(p)[1] == GUI
               for p in related):
            problems.append(f"{name}: included a valid character caller")
    problems.extend(f"no anchored report for {name}" for name, _ in remaining.values())
    if bad_effect != 1:
        problems.append(f"expected one diagnostic on the invalid durability effect, got {bad_effect}")
    return problems


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--game", type=Path, required=True)
    parser.add_argument("--tiger", type=Path, required=True)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="tiger-crafting-scope-") as folder:
        mod = Path(folder)
        expected = fixture(mod)
        reports = run(args, mod, [])
    problems = check(reports, expected)
    print(f"{'FAIL' if problems else 'PASS'} crafting scopes ({len(reports)} findings)", *problems, sep="\n  ")
    return int(bool(problems))


if __name__ == "__main__":
    raise SystemExit(main())
