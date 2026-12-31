# Tests of tickets_pdf.py --check on small fixture trees.
# Run: python3 -m unittest discover -s .husky -p 'test_*.py'
import os
import subprocess
import sys
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SCRIPT = os.path.join(ROOT, ".claude/skills/tickets-pdf/tickets_pdf.py")


class TicketsCheck(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        os.makedirs(os.path.join(self.dir.name, "issues"))
        self.ticket("10", version="0.1")
        self.ticket("11", version="unassigned")
        self.ticket("12", status="done")
        self.release("10")

    def tearDown(self):
        self.dir.cleanup()

    def write(self, path, text):
        with open(os.path.join(self.dir.name, path), "w") as f:
            f.write(text)

    def ticket(self, num, version=None, status="ready-for-agent", blocked="none", split=None):
        lines = [f"# {num}: A ticket", f"**Blocked by:** {blocked}", f"**Status:** {status}", "**Effort:** S"]
        if version is not None:
            lines.append(f"**Version:** {version}")
        if split is not None:
            lines.append(f"**Split into:** {split}")
        self.write(f"issues/{num}-a-ticket.md", "\n\n".join(lines) + "\n")

    def release(self, *rows, version="0.1"):
        table = "".join(f"| {row} | What it builds |\n" for row in rows)
        self.write(f"release-{version}.md", f"| Ticket | What 0.1 builds |\n|---|---|\n{table}")

    def check(self):
        run = subprocess.run([sys.executable, SCRIPT, "--check", self.dir.name], capture_output=True, text=True)
        return run.returncode, run.stderr

    def refused(self, *texts):
        code, err = self.check()
        self.assertEqual(code, 1, err)
        for text in texts:
            self.assertIn(text, err)

    def passes(self):
        self.assertEqual(self.check(), (0, ""))

    def test_versions_that_match_the_list_pass(self):
        self.passes()

    def test_without_a_release_document_no_version_is_needed(self):
        os.remove(os.path.join(self.dir.name, "release-0.1.md"))
        self.ticket("10")
        self.passes()

    def test_an_open_ticket_needs_a_version(self):
        self.ticket("11")
        self.refused("11-a-ticket.md: no **Version:** line")

    def test_an_empty_or_unknown_version_is_refused(self):
        for version in ("", "later", "0.1 or 0.2"):
            self.ticket("11", version=version)
            self.refused("11-a-ticket.md: **Version:** must be")

    def test_a_ticket_of_the_version_must_be_listed(self):
        self.ticket("11", version="0.1")
        self.refused("11-a-ticket.md: version 0.1, but")

    def test_a_listed_ticket_must_have_the_version(self):
        self.release("10", "11", "12", "13")
        self.refused(
            "lists ticket 11, whose **Version:** is unassigned",
            "lists ticket 12, whose **Version:** is missing",
            "ticket 13 doesn't exist",
        )

    def test_a_done_ticket_stays_listed(self):
        self.ticket("10", version="0.1", status="done")
        self.passes()

    def test_a_wontfix_or_split_ticket_is_not_listed(self):
        self.ticket("10", version="0.1", status="wontfix")
        self.refused("ticket 10 is wontfix")
        self.ticket("10", version="0.1", split="11")
        self.refused("ticket 10 was split")

    def test_a_row_without_a_number_or_listed_twice_is_refused(self):
        self.release("10", "10", "New")
        self.refused("ticket 10 is listed twice", "a row `New`")

    def test_an_open_blocker_may_not_come_later(self):
        self.ticket("10", version="0.1", blocked="11")
        self.refused("10-a-ticket.md: version 0.1, but its blocker 11 is unassigned")
        self.ticket("11", version="0.10")
        self.refused("its blocker 11 is 0.10")
        self.ticket("11", version="0.10", status="done")
        self.passes()


if __name__ == "__main__":
    unittest.main()
