"""Exercise real input-remapper macros with an isolated event sink."""
import asyncio
import os
import subprocess
import sys
import unittest
from pathlib import Path
from importlib.util import find_spec
from unittest.mock import patch

from dam import caps


class ClipboardTests(unittest.TestCase):
    def test_keep_user_rules(self):
        old = [dict(input_combination=[dict(type=1, code=c) for c in (46,125)],
                    output_symbol='KEY_X')]
        with self.assertRaises(ValueError):
            caps.add_clipboard(old, 'origin', 125, 'dampicker')
        self.assertEqual(old[0]['output_symbol'], 'KEY_X')

    @unittest.skipUnless(find_spec('inputremapper'), 'requires input-remapper 2')
    def test_release_orders(self):
        # input-remapper loads GTK 3 and the tray tests require GTK 4.
        subprocess.run([sys.executable, '-B', str(Path(__file__).resolve())],
                       cwd=Path(__file__).resolve().parents[1],
                       env=dict(os.environ, PYTHONPATH='.'), timeout=10, check=True)


if __name__ == '__main__':
    class MacroEvents(unittest.IsolatedAsyncioTestCase):
        async def test_release_orders(self):
            from inputremapper.configs.mapping import Mapping
            from inputremapper.injection.macros.parse import Parser

            class Store(dict):
                def is_alive(self):
                    return True

            store = Store()
            for module in ('variable', 'tasks.set'):
                self.enterContext(patch('inputremapper.injection.macros.' + module + '.macro_variables', store))

            for side in caps.SUPERS:
                rules = []
                caps.add_clipboard(rules, caps.ORIGIN, side, 'testmeta')
                if side == 125:
                    rules[0]['output_symbol'] = caps.SUPER_HOLD.replace('dampicker', 'testmeta')
                meta, copy, paste = [Parser.parse(r['output_symbol'], mapping=Mapping(**r), verbose=False)
                                     for r in rules]
                events = []
                async def press(m):
                    m.press_trigger()
                    task = asyncio.create_task(m.run(lambda t,k,v: events.append((k,v))))
                    await asyncio.sleep(0)
                    return task

                for first in (True, False):
                    events.clear()
                    held = await press(meta)
                    for letter, m in ((46, copy), (47, paste)):
                        events.clear()
                        key = await press(m)
                        self.assertEqual(events, [(side,0),(29,1),(42,1),(letter,1)])
                        if first and m is paste:
                            meta.release_trigger()
                            await held
                        m.release_trigger()
                        await key
                        if first and m is paste:
                            self.assertEqual(events[4:], [(side,0),(letter,0),(42,0),(29,0)])
                        else:
                            self.assertEqual(events[4:], [(letter,0),(42,0),(29,0),(side,1)])
                    if not first:
                        meta.release_trigger()
                        await held
                        self.assertEqual(events[-1], (side,0))

    unittest.main(defaultTest="MacroEvents")
