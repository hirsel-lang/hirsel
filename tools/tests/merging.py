#!/usr/bin/env python3
"""The merge driver keeps both sides' additions and either side's removals."""
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'buck2'))
import merging


class LineSets(unittest.TestCase):
    def test_every_row_obeys_three_way_set_membership(self):
        # Exhaust all eight base/ours/theirs membership combinations, including
        # deletion against unchanged, shared additions and both deletions.
        from itertools import product
        combinations = list(product([False, True], repeat=3))
        texts = [''.join(f'row{i}\n' for i, flags in enumerate(combinations) if flags[side])
                 for side in range(3)]
        expected = {f'row{i}' for i, (base, ours, theirs) in enumerate(combinations)
                    if (base and ours and theirs) or (ours and not base) or (theirs and not base)}
        self.assertEqual(set(merging.resolve('crates/example/tests/it/modules.rs', *texts).splitlines()), expected)

    def test_unsorted_lines_keep_order_and_normalize_missing_final_newline(self):
        self.assertEqual(merging.resolve('crates/example/tests/it/modules.rs', 'R\nkeep',
                                         'keep\nzed', 'R\nkeep\nalpha'), 'keep\nzed\nalpha\n')


class PackageEntries(unittest.TestCase):
    PATH = 'compiler/example/hirsel.hcfg'
    BASE = 'P(\n    sources: [\n        ("a.hirsel", "a"),\n    ],\n)\n'

    def side(self, *entries):
        return self.BASE.replace('    ],', ''.join(f'        {e},\n' for e in entries) + '    ],')

    def test_entries_both_sides_add_at_one_place_survive_main_first(self):
        self.assertEqual(merging.resolve(self.PATH, self.BASE, self.side('("m.hirsel", "m")'),
                                         self.side('("c.hirsel", "c")')),
                         self.side('("m.hirsel", "m")', '("c.hirsel", "c")'))

    def test_edits_and_non_entry_additions_stay_conflicts(self):
        edited = self.BASE.replace('"a")', '"b")')
        self.assertIsNone(merging.resolve(self.PATH, self.BASE, edited, self.BASE.replace('"a")', '"c")')))
        self.assertIsNone(merging.resolve(self.PATH, self.BASE, self.side('("m.hirsel", "m")'),
                                          self.BASE.replace('    ],', '        // later\n    ],')))


class GeneratedTables(unittest.TestCase):
    INDEX = 'core/std/API-INDEX.md'
    CAPS = 'core/std/CAPABILITIES.md'

    @staticmethod
    def index(*rows):
        return '# Index\n\n| Module | Extends | Ops | Operations |\n|---|---|---|---|\n' + ''.join(
            f'| [{name}](api/{name}.md) |  | {len(ops.split(", "))} | {ops} |\n' for name, ops in rows) + '\nend\n'

    def test_index_rows_merge_by_module_in_module_order(self):
        base = self.index(('a', 'f'), ('b', 'g'))
        ours = self.index(('a', 'f, f2'), ('b', 'g'))
        theirs = self.index(('a', 'f'), ('a/x', 'h'), ('b', 'g2'))
        self.assertEqual(merging.resolve(self.INDEX, base, ours, theirs),
                         self.index(('a', 'f, f2'), ('a/x', 'h'), ('b', 'g2')))

    def test_one_index_row_edited_by_both_sides_stays_a_conflict(self):
        base = self.index(('a', 'f'))
        self.assertIsNone(merging.resolve(self.INDEX, base, self.index(('a', 'f, f2')), self.index(('a', 'f, f3'))))

    def test_capability_cells_merge_as_module_sets_in_generator_order(self):
        def caps(core, std):
            return f'# Caps\n\n| Domain | Core | Std |\n|---|---|---|\n| Text | {core} | {std} |\n| Other | x |  |\n'
        base = caps('`int`, `string`', '`std.ident`')
        ours = caps('`int`, `string`', '`std.ident`, `std.time`')
        theirs = caps('`string`', '`std.alpha`, `std.ident`')
        self.assertEqual(merging.resolve(self.CAPS, base, ours, theirs),
                         caps('`string`', '`std.alpha`, `std.ident`, `std.time`'))


if __name__ == '__main__':
    unittest.main()
