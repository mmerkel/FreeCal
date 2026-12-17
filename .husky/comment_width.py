"""No line that is only a comment is longer than 90 characters in Rust code.

rustfmt wraps code but not comments. Comments are written to 80; the room up
to 90 spares rewrapping a paragraph for a word. A line with a URL may be
longer.

Usage: comment_width.py [repo-root]. Prints file:line for each refusal.
"""

import os
import re
import sys

ROOT = sys.argv[1] if len(sys.argv) > 1 else "."
SEARCHED = ["core", "src-tauri"]
LIMIT = 90
COMMENT = re.compile(r"^\s*//")


def main():
    refused = []
    for top in SEARCHED:
        for folder, dirs, files in os.walk(os.path.join(ROOT, top)):
            dirs[:] = sorted(d for d in dirs if d != "target")
            for name in sorted(files):
                if not name.endswith(".rs"):
                    continue
                path = os.path.join(folder, name)
                with open(path, encoding="utf-8") as f:
                    for number, line in enumerate(f, 1):
                        width = len(line.rstrip("\n"))
                        if width > LIMIT and COMMENT.match(line) and "://" not in line:
                            refused.append(f"{os.path.relpath(path, ROOT)}:{number}: {width} characters")
    if refused:
        print(f"Comment lines longer than {LIMIT} characters; wrap them at 80:")
        print("\n".join(refused))
        sys.exit(1)


main()
