"""Tests for scripts/java_cache.py: the key moves with every input, a partial or corrupt entry is a
miss, a stored entry restores byte for byte.   python -I scripts/test_java_cache.py"""
import gzip
import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import java_cache as jc  # noqa: E402


def put(path, data):
    with open(path, "wb" if isinstance(data, bytes) else "w") as f:
        f.write(data)


class JavaCacheTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        t = self.tmp.name
        self.cwd = os.path.join(t, "repo")
        self.cache = os.path.join(t, "cache")
        for sub in ("server/teams", "server/rosters", "out"):
            os.makedirs(os.path.join(self.cwd, sub))
        self.team = os.path.join(self.cwd, "server/teams/team_a.xml")
        put(self.team, "<team/>")
        put(os.path.join(self.cwd, "server/rosters/roster_a.xml"), "<roster/>")
        self.jar = os.path.join(t, "a.jar")
        put(self.jar, b"jar-1")
        os.environ["PARITY_CP"] = self.jar
        self.request = {"args": ["server", "teamA", "teamB", "5", "out/seed_{seed}_java.jsonl", "--tier", "3",
                                 "--seed-end", "6", "--reports", "out/seed_{seed}_java_reports.jsonl"],
                        "env": {"FFB_PARITY_ROOT": "x", "FFB_SERVER_REVISION": "u14head"}}

    def tearDown(self):
        os.environ.pop("PARITY_CP", None)
        self.tmp.cleanup()

    def key(self, request=None):
        return jc.plan(request or self.request, self.cwd, self.cache)[0]

    def test_key_moves_with_every_input(self):
        base = self.key()
        self.assertIsNotNone(base)
        r = dict(self.request, env={"FFB_PARITY_ROOT": "elsewhere", "FFB_SERVER_REVISION": "u14head"})
        self.assertEqual(base, self.key(r), "a path-only variable must not move the key")
        for env in ({"FFB_SERVER_REVISION": ""}, {"FFB_SERVER_REVISION": "u14head", "FFB_COVERAGE_BIAS": "1"}):
            self.assertNotEqual(base, self.key(dict(self.request, env=env)), env)
        for i, v in ((1, "teamZ"), (3, "7"), (6, "2")):
            args = list(self.request["args"])
            args[i] = v
            self.assertNotEqual(base, self.key(dict(self.request, args=args)), (i, v))
        put(self.team, "<team changed/>")
        self.assertNotEqual(base, self.key(), "team data")
        put(self.team, "<team/>")
        self.assertEqual(base, self.key())
        os.utime(self.jar, ns=(1, 1))  # a new stamp forces a rehash; same bytes, same key
        self.assertEqual(base, self.key())
        put(self.jar, b"jar-2")
        self.assertNotEqual(base, self.key(), "jar bytes")

    def test_side_output_is_not_cached(self):
        r = dict(self.request, env={"FFB_CLIENT_VIEW_DIR": "v"})
        self.assertIsNone(self.key(r))

    def test_store_restore_and_corrupt_entry_is_a_miss(self):
        key, material, outputs = jc.plan(self.request, self.cwd, self.cache)
        for name, target in outputs:
            put(target, name * 3)
        self.assertIsNone(jc.store_entry(self.cache, key, material, outputs, ["O hello", "E warn"], 0))
        for _, target in outputs:
            os.remove(target)
        lines, rc, files, absent = jc.load_entry(self.cache, key, material, outputs)
        self.assertEqual((lines, rc, absent), (["O hello", "E warn"], 0, set()))
        jc.restore(outputs, files, absent)
        for name, target in outputs:
            self.assertEqual(jc.read(target, "r"), name * 3)
        # corrupt one file: a miss, and the entry is gone
        gz = os.path.join(jc.entry_dir(self.cache, key), outputs[0][0] + ".gz")
        put(gz, gzip.compress(b"other"))
        self.assertIsNone(jc.load_entry(self.cache, key, material, outputs))
        self.assertFalse(os.path.exists(jc.entry_dir(self.cache, key)))

    def test_partial_entry_is_a_miss(self):
        key, material, outputs = jc.plan(self.request, self.cwd, self.cache)
        for name, target in outputs:
            put(target, "x")
        jc.store_entry(self.cache, key, material, outputs, [], 0)
        os.remove(os.path.join(jc.entry_dir(self.cache, key), outputs[-1][0] + ".gz"))
        self.assertIsNone(jc.load_entry(self.cache, key, material, outputs))

    def test_failed_or_incomplete_batch_is_not_stored(self):
        key, material, outputs = jc.plan(self.request, self.cwd, self.cache)
        for name, target in outputs:
            put(target, "x")
        self.assertEqual(jc.store_entry(self.cache, key, material, outputs, [], 1), "rc 1")
        os.remove(outputs[0][1])
        self.assertIn("no Java log", jc.store_entry(self.cache, key, material, outputs, [], 0))
        self.assertIsNone(jc.load_entry(self.cache, key, material, outputs))


if __name__ == "__main__":
    unittest.main()
