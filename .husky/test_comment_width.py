# Tests of comment_width.py on small fixture trees.
# Run: python3 -m unittest discover -s .husky -p 'test_*.py'
import os
import subprocess
import sys
import tempfile
import unittest

SCRIPT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "comment_width.py")


class CommentWidth(unittest.TestCase):
    def run_on(self, text, path="core/src/a.rs"):
        with tempfile.TemporaryDirectory() as root:
            full = os.path.join(root, path)
            os.makedirs(os.path.dirname(full))
            with open(full, "w", encoding="utf-8") as f:
                f.write(text)
            return subprocess.run([sys.executable, SCRIPT, root], capture_output=True, text=True)

    def test_a_long_comment_is_refused_with_its_line(self):
        for start in ["// ", "/// ", "//! ", "    /// "]:
            result = self.run_on("fn a() {}\n" + start.ljust(91, "x") + "\n")
            self.assertEqual(result.returncode, 1)
            self.assertIn("core/src/a.rs:2: 91 characters", result.stdout)

    def test_what_is_accepted(self):
        for line in ["// ".ljust(90, "x"), "// " + "é" * 87, "// https://example.com/" + "x" * 90, 'let a = "' + "x" * 90 + '";']:
            self.assertEqual(self.run_on(line + "\n").returncode, 0, line)

    def test_build_output_is_not_searched(self):
        self.assertEqual(self.run_on("// " + "x" * 90, "src-tauri/target/a.rs").returncode, 0)


if __name__ == "__main__":
    unittest.main()
