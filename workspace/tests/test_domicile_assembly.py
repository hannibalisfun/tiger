"""Check CK3 domicile and assembly signatures through the shared runner."""

import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

from test_lookup import run, script


class DomicileAssemblyTests(unittest.TestCase):
    def test_depth_and_character_links(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            game, mod = root / "ck3", root / "mod"
            shutil.copytree(run.ROOT / "tests/files/ck3", game)
            (game / "launcher").mkdir()
            (game / "launcher/launcher-settings.json").write_text('{"rawVersion":"1.21.1.1"}')
            script(game, "game/events/witch_events.txt", "")
            script(mod, "localization/english/test_l_english.yml", 'l_english:\n domicile_test: "Test"\n')
            script(mod, "gfx/interface/test.png", "")
            script(mod, "common/domiciles/types/test.txt", """
test = {
    domicile_building_slots = {
        main = { slot_type = main depth = 40 }
        external_slot_1 = { depth = bad_slot }
    }
    domicile_asset = {
        layer = { texture = "gfx/interface/test.png" depth = 33 }
        layer = { texture = "gfx/interface/test.png" depth = bad_layer }
    }
    depth = 40
}
""")
            script(mod, "common/on_action/assembly.txt", """
on_death = {
    trigger = {
        is_ceremonial_liege = no
        is_governor = yes
        ceremonial_liege = { is_governor = no }
        ceremonial_liege_title = {
            is_capital_barony = no
            any_full_assembly_member = { is_ai = yes }
            is_ceremonial_liege = yes
        }
        ceremonial_liege = { is_capital_barony = yes }
    }
    effect = {
        primary_title = {
            every_full_assembly_member = { limit = { is_governor = no } add_prestige = 1 }
        }
        every_full_assembly_member = { add_prestige = 2 }
    }
}
""")
            result = subprocess.run(
                [sys.executable, "-B", str(run.ROOT / "workspace/run.py"), "--game", str(game),
                 "--mod", str(mod), "--json"], capture_output=True, encoding="utf-8")
            self.assertEqual(result.returncode, 1, result.stderr)
            reports = json.loads(result.stdout)["reports"]
            self.assertCountEqual([r["locations"][0]["line"].strip() for r in reports], [
                "external_slot_1 = { depth = bad_slot }",
                'layer = { texture = "gfx/interface/test.png" depth = bad_layer }',
                "depth = 40",
                "is_ceremonial_liege = yes",
                "ceremonial_liege = { is_capital_barony = yes }",
                "every_full_assembly_member = { add_prestige = 2 }",
            ], reports)
            self.assertEqual(sum(r["key"] == "scopes" for r in reports), 3)


if __name__ == "__main__":
    unittest.main()
