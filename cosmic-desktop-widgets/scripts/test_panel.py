import unittest
from panel import change, ENTRY


class PanelTests(unittest.TestCase):
    def test_preserves_order_and_undo(self):
        for original in [
            'Some((["a","b"],["right"]))',
            'Some(([\n    "a",\n    "b",\n], [\n    "c",\n]))',
            'Some((["a", "b", "c"], []))',
        ]:
            updated = change(original)
            self.assertEqual(updated.split('"')[5], ENTRY.strip('"'))
            self.assertEqual(change(updated), updated)
            self.assertEqual(change(updated, remove=True), original)

    def test_no_duplicate_or_destructive_reset(self):
        for invalid in ['None', 'Some(([], []))', f'Some((["a","b"], [{ENTRY}]))']:
            with self.assertRaises(ValueError):
                change(invalid)


if __name__ == '__main__':
    unittest.main()
