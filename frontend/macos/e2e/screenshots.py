#!/usr/bin/env python3
"""The screenshots in docs/assets/screenshots.

Stages demonstration data on a scratch Janus home with the end-to-end test's drivers, in English
and in Chinese, and pictures eight pages of the app in the light and the dark appearance: the start
page, a project, a task while its team works, the same one delivered, the inbox, the steward, the
person's own page in the steward's wiki, and a chat with the project hub that has handed three pieces of
work out.
The scripted agent says and writes what `content.json` gives it, and the stand-in steward what
its lines file gives it, so the pages show plausible work, not test strings.
The pictures are converted to sRGB and reduced to 256 colours with ImageMagick. Taken again when
a page they show has changed; look at each one before committing it (`--out` leaves the checkout alone).
The screen stays unlocked and the app in front meanwhile: a window behind another has grey buttons and no cursor.
With `--vm` they are taken in the tests' virtual machine instead, so this Mac may be locked or in use.

Usage: frontend/macos/e2e/screenshots.py [--lang en|zh ...] [--out DIR] [--vm] [--keep]
"""

import argparse
import contextlib
import json
import os
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import time
import urllib.parse

# Imports from e2e/ must not leave __pycache__ in the checkout (AGENTS.md rule 9).
sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
# The server harness every part's end-to-end tests share (backend/e2e/lib.py).
sys.path[:0] = [HERE, os.path.join(HERE, "..", "..", "..", "backend", "e2e")]

from app import APP_BUILT, App, app_files  # noqa: E402
import vm  # noqa: E402
from lib import ROOT, SCRATCH, SERVER_BUILT, Fake, Failure, Registry, Server, free_addr, git_repo, home_db, http, run, say, server_files, stand_in_runtimes, wait  # noqa: E402
from product import build  # noqa: E402
from stand_in_steward import stand_in_sidecar  # noqa: E402

# Team paths show in the pictures, so the scratch directory is a short one that names nobody.
BASE = "/tmp/demo"
MARK = os.path.join(BASE, ".janus-screenshots")
SRGB = "/System/Library/ColorSync/Profiles/sRGB Profile.icc"
PAGES = ("start", "project", "session", "delivery", "inbox", "steward", "steward-wiki", "project-hub")

EXPORT_PY = '''"""Invoices as CSV rows."""
import csv
import io

COLUMNS = ["number", "issued", "customer", "net", "tax", "total", "currency"]


def invoice_rows(invoices):
    """Yield CSV lines for `invoices`, header first. Amounts keep two decimals."""
    buf = io.StringIO()
    out = csv.writer(buf)
    out.writerow(COLUMNS)
    for inv in invoices:
        out.writerow([inv.number, inv.issued.isoformat(), inv.customer,
                      f"{inv.net:.2f}", f"{inv.tax:.2f}", f"{inv.total:.2f}", inv.currency])
        yield buf.getvalue()
        buf.seek(0)
        buf.truncate()
'''
TEST_EXPORT_PY = '''from decimal import Decimal

from ledger.export import invoice_rows
from tests.factories import invoice


def test_amounts_keep_two_decimals():
    rows = "".join(invoice_rows([invoice(net=Decimal("1280"), currency="EUR")]))
    assert "1280.00" in rows and "EUR" in rows


def test_fields_are_escaped():
    rows = "".join(invoice_rows([invoice(customer='Acme, "North"')]))
    assert '"Acme, ""North"""' in rows
'''
API_OLD = '''from fastapi import APIRouter

from ledger.models import invoices_between

router = APIRouter()


@router.get("/invoices")
def list_invoices(start: str, end: str):
    return [i.as_dict() for i in invoices_between(start, end)]
'''
API_NEW = '''from fastapi import APIRouter, HTTPException
from fastapi.responses import StreamingResponse

from ledger.export import invoice_rows
from ledger.models import count_between, invoices_between

router = APIRouter()


@router.get("/invoices")
def list_invoices(start: str, end: str):
    return [i.as_dict() for i in invoices_between(start, end)]


@router.get("/invoices/export")
def export_invoices(start: str, end: str):
    if count_between(start, end) > 10_000:
        raise HTTPException(422, "range has more than 10000 invoices")
    return StreamingResponse(invoice_rows(invoices_between(start, end)), media_type="text/csv")
'''
TEST_API_OLD = "def test_list(client):\n    assert client.get('/invoices', params={'start': 'a', 'end': 'b'}).status_code == 200\n"
TEST_API_NEW = TEST_API_OLD + '''

def test_export_cap(client, many_invoices):
    r = client.get("/invoices/export", params={"start": "2020-01-01", "end": "2026-12-31"})
    assert r.status_code == 422
'''
DOCS_OLD = "# API\n\n## GET /invoices\n\nLists invoices issued between `start` and `end`.\n"
DOCS_NEW = DOCS_OLD + "\n## GET /invoices/export\n\nStreams the invoices issued between `start` and `end` as CSV. Returns `422` above 10,000 invoices.\n"
PAGING_OLD = '''"""The invoice list, a page at a time."""


def page(invoices, number, size=50):
    """Page `number` of `invoices`, newest first."""
    ordered = sorted(invoices, key=lambda i: i.issued, reverse=True)
    return ordered[(number - 1) * size:number * size]
'''
PAGING_NEW = PAGING_OLD.replace("key=lambda i: i.issued,", "key=lambda i: (i.issued, i.number),")
TEST_PAGING_PY = '''from datetime import date

from ledger.paging import page
from tests.factories import invoice


def test_pages_neither_repeat_nor_skip():
    same_day = [invoice(number=n, issued=date(2026, 11, 30)) for n in range(500)]
    seen = [i.number for n in range(1, 11) for i in page(same_day, n)]
    assert sorted(seen) == list(range(500))
'''
LEDGER_FILES = {
    "README.md": "# ledger\n\nInvoices and tax for the back office.\n",
    "ledger/__init__.py": "",
    "ledger/api.py": API_OLD,
    "ledger/models.py": "def invoices_between(start, end):\n    return []\n\n\ndef count_between(start, end):\n    return 0\n",
    "ledger/paging.py": PAGING_OLD,
    "docs/api.md": DOCS_OLD,
    "CHANGELOG.md": "# Changelog\n\n## Unreleased\n",
    "tests/test_api.py": TEST_API_OLD,
}
# What each subtask writes, how long it works, and what its session reports.
FILES = {
    "T1": {"ledger/export.py": EXPORT_PY, "tests/test_export.py": TEST_EXPORT_PY},
    "T2": {"ledger/api.py": API_NEW, "tests/test_api.py": TEST_API_NEW},
    "T3": {"docs/api.md": DOCS_NEW, "CHANGELOG.md": "# Changelog\n\n## Unreleased\n\n- `GET /invoices/export` streams invoices as CSV.\n"},
    "guide": {"docs/on-call.md": "# On call\n\nPages go out through [the pager](https://pager.example.com).\n"},
    "H1": {"docs/onboarding.md": "# Onboarding\n\nStart with the [handbook](https://example.com/handbook).\n"},
    "S1": {"config/flags.yaml": "checkout_v2:\n  rollout: 5\n"},
    "M1": {"ledger/rates.py": '"""Exchange rates by day."""\n'},
    "M2": {"ledger/invoices.py": '"""Invoices in the customer\'s currency."""\n'},
}
TOKENS = {"T1": 38400, "T2": 52100, "T3": 41700, "C1": 29300, "C2": 11200, "C3": 24600, "H1": 12800, "H2": 9400, "S1": 17600, "M1": 21300, "M2": 26800}
CONTEXT = {"T1": 41000, "T2": 58000, "T3": 36000, "C1": 47000, "C2": 21000, "C3": 39000, "H1": 22000, "H2": 19000, "S1": 26000, "M1": 28000, "M2": 34000}
COST = {"T1": 0.21, "T2": 0.29, "T3": 0.23, "C1": 0.16, "C2": 0.06, "C3": 0.13, "H1": 0.07, "H2": 0.05, "S1": 0.1, "M1": 0.12, "M2": 0.15}
SECONDS = {"T1": 34, "T2": 46, "T3": 26, "C1": 30}

TEXTS = {
    "en": {
        "language": "en",
        "preset": "Product dev",
        # The default digital employees go by their English names here; their duties are only in Chinese.
        "duties": {
            "zhang-yiming": "Lead: breaks the goal down, sequences and assigns the work, tracks progress and risk, delivers",
            "qiu-bojun": "Designs, writes code, fixes bugs and adds tests; code and configuration changes go here",
            "lei-jun": "Designs and runs tests and looks for what is wrong with others' changes; reads, never edits, while at it",
        },
        "shared_context": "Python 3.12 with pytest. Money is Decimal, never float. Public API changes need an entry in docs/api.md.",
        "old_goal": "Fix rounding in tax totals",
        "old_report": "## Conclusion\nTax totals now round half-up per line before summing; the three invoices from the bug report come out right.",
        "goal": "Add CSV export for invoices, with tests and API docs",
        "report": ("## Conclusion\nInvoices can now be exported as CSV: `GET /invoices/export` streams the file, with tests and API docs. "
                   "Junzi looked for what is wrong with it and found one error, fixed before this delivery.\n\n"
                   "## What was done\n\n- **T1** Bojun added the CSV serializer in `ledger/export.py`, with unit tests.\n"
                   "- **T2** Bojun exposed `GET /invoices/export`; it streams rows and rejects oversized ranges with 422.\n"
                   "- **T3** Bojun documented the endpoint and added a changelog entry.\n"
                   "- **Critique** Junzi checked a real export against the database: it sent invoices without the last day of the range. Fixed in T2.\n"),
        "subtasks": [
            {"id": "T1", "title": "CSV serializer for invoices", "member": "qiu-bojun-1", "owns": ["ledger/export.py", "tests/test_export.py"],
             "description": "Add ledger/export.py that turns invoices into CSV rows, as a generator so the endpoint can stream it.",
             "accept": ["Amounts keep two decimals and the currency code", "Fields with commas, quotes or newlines are escaped"]},
            {"id": "T2", "title": "GET /invoices/export endpoint", "member": "qiu-bojun-1", "deps": ["T1"], "critique": True, "owns": ["ledger/api.py", "tests/test_api.py"],
             "description": "Expose the export over HTTP for a date range. Stream it; refuse ranges that are too large.",
             "accept": ["Rows are streamed, not collected in memory", "Ranges over 10,000 rows are rejected with 422"]},
            {"id": "T3", "title": "API docs and changelog", "member": "qiu-bojun-1", "deps": ["T2"], "owns": ["docs/api.md", "CHANGELOG.md"],
             "description": "Document the new endpoint in docs/api.md and add a changelog entry.",
             "accept": ["docs/api.md lists the parameters, the columns and the 422 error", "CHANGELOG.md has an entry under Unreleased"]},
        ],
        "results": {
            "T1": {"thought": "The endpoint will stream, so this should be a generator over the csv module rather than one big string.",
                   "plan": ["Read ledger/models.py", "Write ledger/export.py", "Add unit tests", "Run the tests"],
                   "summary": "Added `ledger/export.py`: `invoice_rows()` yields CSV lines from any iterable of invoices, header first."},
            "T2": {"thought": "Count first so an oversized range fails before any row is sent.",
                   "plan": ["Read ledger/api.py", "Add the export route", "Add API tests", "Run the tests"],
                   "summary": "`GET /invoices/export?start=&end=` streams the CSV and answers 422 above 10,000 rows."},
            "T3": {"thought": "The docs need the column list; the changelog needs one line.",
                   "plan": ["Read docs/api.md", "Document GET /invoices/export", "Add the changelog entry", "Check the links"],
                   "summary": "Documented `GET /invoices/export` in docs/api.md and added a changelog entry.",
                   "command": "markdownlint docs/api.md CHANGELOG.md", "output": "markdownlint docs/api.md: no issues"},
        },
        # The critiques of the main run, by round: C1 and C2 of the endpoint, C3 of the whole result.
        "critiques": {
            "C1": {"thought": "Run everything from a clean checkout, then compare a real export with the database.",
                   "plan": ["Run the full suite", "Export October from a seeded database", "Compare with the rows in the database"],
                   "command": "pytest -q", "output": "41 passed in 3.2s",
                   "found": [{"subtask": "T2", "what": "The last day of the range is left out: an export of October has no invoice from the 31st.",
                              "basis": "curl -s 'localhost:8000/invoices/export?start=2026-10-01&end=2026-10-31' | wc -l prints 211; the database has 218 invoices in October, 7 of them issued on the 31st."}]},
            "C2": {"command": "pytest -q", "output": "42 passed in 3.3s"},
            "C3": {"command": "pytest -q", "output": "42 passed in 3.3s"},
        },
        "memories": [
            {"kind": "howto", "title": "Running the tests", "hook": "uv run pytest -q; API tests need LEDGER_DB=:memory:", "body": "Run `uv run pytest -q`. The API tests read `LEDGER_DB`; set it to `:memory:`."},
            {"kind": "pitfall", "title": "Money is Decimal", "hook": "float amounts fail the rounding tests", "body": "Build amounts with Decimal('...'). A float anywhere on the way fails tests/test_tax.py."},
        ],
        # (name, prompt, cron, what it says after a wake)
        "loops": [
            ("Issue triage", "Look at the issue tracker for new bug reports.\nAnswer what a sentence can answer; dispatch real bugs as runs.", "0 * * * *",
             "2 new issues: answered #412, dispatched #415 as a run."),
            ("Dependency watch", "Check the lockfile against new security advisories.", "0 9 * * 1-5", "No advisories against the lockfile today."),
        ],
        "dispatch": "Fix duplicate rows when an invoice has two tax lines (#415)",
        "store_goal": "Put the new checkout behind a feature flag and roll it out to 5%",
        "store_subtask": {"id": "S1", "title": "Feature flag and rollout config", "member": "qiu-bojun-1",
                       "description": "Add the checkout_v2 flag at 5% and push the branch for review.",
                       "accept": ["config/flags.yaml has checkout_v2 at 5%"]},
        "ask": {"question": "Exports are capped at 10,000 rows per request. Keep the cap, or add paging for larger ranges?\nIt decides how big an export can get; only you know how the reports are used.",
                "options": ["Keep the cap", "Add paging"]},
        "store_ask": {"question": "Roll out to 5% of all shoppers, or only to signed-in ones?\nIt decides who sees the new checkout first, and only you know the launch plan.",
                      "options": ["All shoppers", "Signed-in only"], "recommend": "Signed-in only"},
        "hand_goal": "Fix the broken links in the onboarding guide",
        "hand_report": "## Conclusion\nAll 6 broken links in the onboarding guide are fixed, and the link checker finds none left.",
        "hand_subtasks": [
            {"id": "H1", "title": "Fix broken links", "member": "qiu-bojun-1", "owns": ["docs/onboarding.md"],
             "description": "Find and fix the broken links in docs/onboarding.md.", "accept": ["The link checker reports no broken links"]},
            {"id": "H2", "title": "Check the links", "member": "lei-jun", "deps": ["H1"],
             "description": "Check every link in the guide yourself.", "accept": ["Every link in the guide resolves"]},
        ],
        "hand_results": {
            "H1": {"summary": "Fixed 6 broken links in docs/onboarding.md."},
            "H2": {"summary": "All 23 links resolve."},
        },
        # A chat with the project hub: what the person says, the three pieces of work it hands out (to Claude
        # Code, to Codex and to the team), and what it says once the first came back and is merged.
        "project-hub": {
            "duty": "Hears what you want, hands it to an Agent or a team, and checks the result before telling you",
            "ask": ("Three things to get done for invoices\n1. Page 2 of the invoice list repeats rows from page 1\n"
                    "2. Customer search should forgive typos\n3. Invoices in more than one currency, from January"),
            "thought": "The first two touch different files, so they can go out at once. Currencies reach the data, the API and the tax totals: that is a team's work.",
            "look": ("rg -n 'sorted|page' ledger", "ledger/paging.py:6: ordered = sorted(invoices, key=lambda i: i.issued, reverse=True)"),
            "said": "All three are out: one Agent each for the first two, the team for currencies. I'll check what comes back.",
            "paging": {"title": "Stop repeated rows between pages",
                       "goal": "Page 2 of the invoice list repeats rows from page 1. page() in ledger/paging.py sorts by date alone, so invoices of one day have no fixed order. Done when paging through 500 invoices of one day shows each exactly once.",
                       "thought": "Sorting by date alone leaves ties. The invoice number is unique, so it settles them.",
                       "say": "Fixed. Invoices are now sorted by date and then by number, so their order no longer changes between pages.\n\nThe new test pages through 500 invoices of one day and sees each once. All 43 tests pass."},
            "search": {"title": "Forgive typos in customer search",
                       "goal": "Customer search only finds exact matches. Let it find a customer when a letter or two is wrong, without slowing the list down.",
                       "thought": "Compare the names letter by letter, but only once an exact match finds nobody."},
            "currency": {"title": "Invoices in several currencies",
                         "goal": "Issue invoices in the customer's currency: amounts, tax totals and the API",
                         "rates": "Added `ledger/rates.py`: the rate of any day, or of the last one before it.",
                         "subtasks": [
                             {"id": "M1", "title": "Exchange rates by day", "member": "qiu-bojun-1", "owns": ["ledger/rates.py"],
                              "description": "Store the rate of each day.", "accept": ["A day without a rate uses the last one before it"]},
                             {"id": "M2", "title": "Amounts in the invoice's currency", "member": "qiu-bojun-1", "deps": ["M1"], "owns": ["ledger/invoices.py"],
                              "description": "Keep the currency with every amount.", "accept": ["Tax totals round in the invoice's currency"]}]},
            "check": {"thought": "Its own test passes. Try the real list as well before merging.",
                      "commands": [("uv run pytest -q", "43 passed in 3.4s"), ("git merge --ff-only", "Fast-forward")]},
            "report": ("**The repeated rows are gone, and the fix is merged.** Invoices of the same day had no fixed order, so they moved between pages. "
                       "I paged through 500 invoices of one day myself: each shows exactly once, and all 43 tests pass.\n\n"
                       "Customer search and currencies are still under way."),
        },
        # The steward: a Downloads folder it reads, what the person said in Claude
        # Code, and three exchanges. `files` are the folder's; `said` the person's session lines.
        "steward": {
            "folder": "Downloads",
            "files": {"Q3 revenue report.xlsx": "", "Contract draft - Northwind.docx": "", "Invoice 2026-11.pdf": "",
                      "notes from the offsite.txt": "Offsite notes: hire a second QA engineer, move the release to Thursdays."},
            "said": ["I promised Maria the Q3 revenue report by Friday", "Tell Sam the API docs will be ready Wednesday"],
            "brief": "## Today\n- Maria is waiting on the **Q3 revenue report**; you promised it by Friday.\n- Sam asked about the API docs; you said Wednesday.\n- Your Downloads folder has the Northwind contract draft you may want to review.",
            "talk": [
                ("Who is waiting on me this week?",
                 [("add_follow_up", {"text": "Send Maria the Q3 revenue report by Friday"}),
                  ("add_follow_up", {"text": "Send Sam the API docs by Wednesday"})],
                 "Two people:\n\n- **Maria** is waiting on the Q3 revenue report; you promised it by Friday.\n- **Sam** asked about the API docs; you said Wednesday.\n\nBoth are on your follow-ups.\n\nBased on: Agent sessions, 2 items"),
                ("I sent Sam the API docs this morning",
                 [("close_follow_up", {"id": "Send Sam the API docs by Wednesday", "why": "You sent Sam the API docs this morning."})],
                 "Closed the follow-up for Sam's API docs. Maria's Q3 revenue report is still open."),
                ("I'm in Berlin Tuesday to Thursday next week",
                 [("edit_page", {"page": time.strftime("%Y-%m-%d"), "kind": "journal", "add": [{"section": "What happened", "text": "Said they'll be in Berlin Tuesday to Thursday next week"}]})],
                 "Noted."),
                ("Have someone fix the stale links in the on-call guide too",
                 [("dispatch", {"goal": "Fix the stale links in the on-call guide; the link check passes", "project": "handbook"})],
                 "Drafted for handbook's project hub. It starts when you say go."),
            ],
            # Its wiki: what was said to agents over the last days (which agent, how many days ago, the
            # person's lines), and the pages written from it. Each item: its section, its words, and
            # the words it rests on, found in one of those sessions, in `said` or in a file.
            "sessions": [
                ("codex", 9, ["Add a notes column to customers", "Good, commit it. From now on, keep commit messages to one line"]),
                ("claude", 6, ["Tax is off by a cent on some invoices, find out why", "Write a test that shows it before you fix it, every time"]),
                ("codex", 4, ["Compare the two exchange rate services and pick one", "Always give me the answer first, then the reasons"]),
                ("claude", 2, ["Should the export do Excel as well? Accounting works in ledger all day", "If the standard library can do it, don't add a dependency",
                               "When you're not sure, ask me instead of guessing"]),
                ("codex", 1, ["The note beside the export button is too long", "Text in the app should always be one short sentence"]),
            ],
            "pages": [
                {"page": "ledger", "kind": "project", "add": [("Status", "Invoices and tax, for accounting", ["Accounting works in ledger all day"])]},
                {"page": "Maria", "kind": "person", "add": [("With you", "Waiting on the Q3 revenue report, promised by Friday", ["I promised Maria the Q3 revenue report by Friday"])]},
                {"page": "Sam", "kind": "person", "add": [("With you", "Works from your API docs", ["Tell Sam the API docs will be ready Wednesday"])]},
                {"page": "Me", "kind": "me", "summary": "Builds [[ledger]], the invoicing app accounting uses.", "add": [
                    ("Who and work", "Reports revenue to [[Maria]], works with [[Sam]] on the API",
                     ["I promised Maria the Q3 revenue report by Friday", "Tell Sam the API docs will be ready Wednesday"]),
                    ("Ways of working", "The answer first, then the reasons", ["Always give me the answer first, then the reasons"]),
                    ("Ways of working", "A test that shows the bug, before the fix", ["Write a test that shows it before you fix it, every time"]),
                    ("Ways of working", "Ask when unsure instead of guessing", ["When you're not sure, ask me instead of guessing"]),
                    ("Preferences", "The standard library before a new dependency", ["If the standard library can do it, don't add a dependency"]),
                    ("Preferences", "Text in an app is one short sentence", ["Text in the app should always be one short sentence"]),
                    ("Preferences", "Commit messages are one line", ["From now on, keep commit messages to one line"])]},
            ],
            # The number of an item's source on that page, as its button is called.
            "source": "Citation {n}",
            # What handbook's project hub does with it once sent (the demonstration video).
            "guide": {"title": "Fix the links in docs/on-call.md",
                      "goal": "Two links in docs/on-call.md lead nowhere. Point them at the pages that took their place. Done when the link check passes.",
                      "said": "One file, so it goes to Claude Code. I'll run the link check myself before telling you.",
                      "say": "Both links lead to the right pages again. The link check passes.",
                      "report": "**The on-call guide's links work again, and the fix is merged.** Two were stale. I ran the link check myself: nothing is broken."},
        },
    },
    "zh": {
        "language": "zh-Hans",
        "preset": "产品研发",
        "duties": {},
        "shared_context": "Python 3.12，测试用 pytest。金额一律用 Decimal，不用 float。对外接口有变化时，在 docs/api.md 里补上说明。",
        "old_goal": "修复税额合计的舍入",
        "old_report": "## 结论\n税额现在逐行四舍五入后再求和，缺陷报告里的三张发票都算对了。",
        "goal": "给发票加上 CSV 导出，补上测试和接口文档",
        "report": ("## 结论\n发票可以导出成 CSV 了：`GET /invoices/export` 以流的方式返回文件，测试和接口文档都已补上。雷军给成果挑错时找到一处错误，交付之前已经改好。\n\n"
                   "## 做了什么\n\n- **T1** 求伯君在 `ledger/export.py` 里加了 CSV 序列化，带单元测试。\n"
                   "- **T2** 求伯君加了 `GET /invoices/export`，逐行输出，范围过大时返回 422。\n"
                   "- **T3** 求伯君写了接口文档和更新记录。\n"
                   "- **挑错** 雷军把一次真实导出和数据库逐行比对，发现漏了范围里的最后一天，已在 T2 改好。\n"),
        "subtasks": [
            {"id": "T1", "title": "发票的 CSV 序列化", "member": "qiu-bojun-1", "owns": ["ledger/export.py", "tests/test_export.py"],
             "description": "新增 ledger/export.py，把发票转成 CSV 行；写成生成器，接口可以直接流式输出。",
             "accept": ["金额保留两位小数并带币种", "含逗号、引号或换行的字段正确转义"]},
            {"id": "T2", "title": "GET /invoices/export 接口", "member": "qiu-bojun-1", "deps": ["T1"], "critique": True, "owns": ["ledger/api.py", "tests/test_api.py"],
             "description": "按日期范围通过 HTTP 导出发票。流式输出；范围过大时拒绝。",
             "accept": ["逐行输出，不在内存里拼出整个文件", "超过 10,000 行的范围返回 422"]},
            {"id": "T3", "title": "接口文档和更新记录", "member": "qiu-bojun-1", "deps": ["T2"], "owns": ["docs/api.md", "CHANGELOG.md"],
             "description": "在 docs/api.md 里写明新接口，并在更新记录里加一条。",
             "accept": ["docs/api.md 写明参数、各列和 422 错误", "CHANGELOG.md 的 Unreleased 下有一条记录"]},
        ],
        "results": {
            "T1": {"thought": "接口要流式输出，所以这里用 csv 模块写成生成器，不拼一个大字符串。",
                   "plan": ["读 ledger/models.py", "写 ledger/export.py", "补单元测试", "运行测试"],
                   "summary": "新增 `ledger/export.py`：`invoice_rows()` 从任意一组发票逐行生成 CSV，第一行是表头。"},
            "T2": {"thought": "先数行数，范围过大时在输出第一行之前就拒绝。",
                   "plan": ["读 ledger/api.py", "加导出路由", "补接口测试", "运行测试"],
                   "summary": "`GET /invoices/export?start=&end=` 流式返回 CSV，超过 10,000 行时返回 422。"},
            "T3": {"thought": "文档要列出各列，更新记录加一行。",
                   "plan": ["读 docs/api.md", "写 GET /invoices/export 的说明", "加更新记录", "检查链接"],
                   "summary": "在 docs/api.md 里写明了 `GET /invoices/export`，并加了一条更新记录。",
                   "command": "markdownlint docs/api.md CHANGELOG.md", "output": "markdownlint docs/api.md：没有问题"},
        },
        "critiques": {
            "C1": {"thought": "在干净的目录里跑全部测试，再拿一次真实导出和数据库比对。",
                   "plan": ["运行全部测试", "从有数据的库里导出 10 月", "和数据库里的行比对"],
                   "command": "pytest -q", "output": "41 passed in 3.2s",
                   "found": [{"subtask": "T2", "what": "漏了范围里的最后一天：导出 10 月时没有 31 日的发票。",
                              "basis": "curl -s 'localhost:8000/invoices/export?start=2026-10-01&end=2026-10-31' | wc -l 得到 211 行；数据库里 10 月有 218 张发票，其中 7 张是 31 日开的。"}]},
            "C2": {"command": "pytest -q", "output": "42 passed in 3.3s"},
            "C3": {"command": "pytest -q", "output": "42 passed in 3.3s"},
        },
        "memories": [
            {"kind": "howto", "title": "怎么跑测试", "hook": "uv run pytest -q；接口测试要设 LEDGER_DB=:memory:", "body": "运行 `uv run pytest -q`。接口测试读 `LEDGER_DB`，设成 `:memory:`。"},
            {"kind": "pitfall", "title": "金额用 Decimal", "hook": "用 float 会让舍入测试失败", "body": "金额用 Decimal('...') 构造，中间任何一步出现 float，tests/test_tax.py 就会失败。"},
        ],
        "loops": [
            ("Issue 分拣", "看看 issue 里有没有新的缺陷报告。\n一句话能答的直接答，真的缺陷派成任务。", "0 * * * *",
             "2 个新 issue：#412 已回答，#415 派成了任务。"),
            ("依赖巡检", "对照最新的安全公告检查锁文件。", "0 9 * * 1-5", "今天没有涉及锁文件的安全公告。"),
        ],
        "dispatch": "修复一张发票有两行税时导出重复行（#415）",
        "store_goal": "把新结账页放到功能开关后面，先放量 5%",
        "store_subtask": {"id": "S1", "title": "功能开关和放量配置", "member": "qiu-bojun-1",
                       "description": "加上 checkout_v2 开关，放量 5%，推送分支等待评审。",
                       "accept": ["config/flags.yaml 里 checkout_v2 是 5%"]},
        "ask": {"question": "导出每次最多 10,000 行。保留这个上限，还是给更大的范围加分页？\n这决定一次能导出多大的范围，只有你知道报表怎么用。",
                "options": ["保留上限", "加分页"]},
        "store_ask": {"question": "放量给全部顾客的 5%，还是只给已登录顾客？\n这决定谁先看到新结账页，只有你知道上线计划。",
                      "options": ["全部顾客", "只给已登录顾客"], "recommend": "只给已登录顾客"},
        "hand_goal": "修好入职指南里的失效链接",
        "hand_report": "## 结论\n入职指南里 6 个失效链接都修好了，链接检查没有再报错。",
        "hand_subtasks": [
            {"id": "H1", "title": "修复失效链接", "member": "qiu-bojun-1", "owns": ["docs/onboarding.md"],
             "description": "找出并修好 docs/onboarding.md 里的失效链接。", "accept": ["链接检查不再报失效链接"]},
            {"id": "H2", "title": "检查链接", "member": "lei-jun", "deps": ["H1"],
             "description": "自己把指南里的每个链接检查一遍。", "accept": ["指南里的每个链接都能打开"]},
        ],
        "hand_results": {
            "H1": {"summary": "修好了 docs/onboarding.md 里的 6 个失效链接。"},
            "H2": {"summary": "23 个链接都能打开。"},
        },
        "project-hub": {
            "duty": "",
            "ask": ("发票这周要做三件事\n1. 发票列表翻到第 2 页，会重复出现第 1 页的几行\n"
                    "2. 搜客户时，名字打错一两个字也要能找到\n3. 一月起要给海外客户开票，发票得支持多种货币"),
            "thought": "前两件改的文件不同，可以同时派。多币种要动数据、接口和税额，是团队的活。",
            "look": ("rg -n 'sorted|page' ledger", "ledger/paging.py:6: ordered = sorted(invoices, key=lambda i: i.issued, reverse=True)"),
            "said": "三件都派出去了。前两件互不相干，各交给一个 Agent；多币种要一起改数据、接口和税额，整件交给团队。做完我先核对，再告诉你。",
            "paging": {"title": "修复翻页时重复的行",
                       "goal": "发票列表翻到第 2 页，会重复出现第 1 页的几行。ledger/paging.py 的 page() 只按日期排序，同一天的发票没有固定顺序。做完的标准：同一天的 500 张发票从头翻到尾，每张正好出现一次。",
                       "thought": "只按日期排，同一天的分不出先后。发票号是唯一的，用它来定。",
                       "say": "修好了。发票现在先按日期、再按发票号排，翻页时顺序不会再变。\n\n新加的测试把同一天的 500 张发票从头翻到尾，每张只出现一次。43 个测试全部通过。"},
            "search": {"title": "搜客户时容忍错字",
                       "goal": "现在搜客户要一字不差才能找到。让它在错一两个字时也能找到，列表不能因此变慢。",
                       "thought": "先找一字不差的，找不到再逐字比对，列表就不会变慢。"},
            "currency": {"title": "发票支持多种货币",
                         "goal": "按客户的货币开发票：金额、税额合计和接口都要支持",
                         "rates": "新增 `ledger/rates.py`：取某一天的汇率，没有就用之前最近一天的。",
                         "subtasks": [
                             {"id": "M1", "title": "每天的汇率", "member": "qiu-bojun-1", "owns": ["ledger/rates.py"],
                              "description": "存下每天的汇率。", "accept": ["某天没有汇率时，用之前最近一天的"]},
                             {"id": "M2", "title": "金额带上发票的货币", "member": "qiu-bojun-1", "deps": ["M1"], "owns": ["ledger/invoices.py"],
                              "description": "每个金额都带着货币。", "accept": ["税额合计按发票的货币舍入"]}]},
            "check": {"thought": "它自己的测试过了。合并前我再拿真实的列表试一遍。",
                      "commands": [("uv run pytest -q", "43 passed in 3.4s"), ("git merge --ff-only", "Fast-forward")]},
            "report": ("**翻页重复修好了，已经合并。** 同一天的发票原来没有固定顺序，翻页时会错位。"
                       "我自己把同一天的 500 张发票从头翻到尾，每张正好出现一次；43 个测试全部通过。\n\n"
                       "搜客户和多币种还在做，做完我再告诉你。"),
        },
        "steward": {
            "folder": "下载",
            "files": {"第三季度营收报表.xlsx": "", "合作合同草稿-星河.docx": "", "发票-2026-11.pdf": "",
                      "团建会议记录.txt": "团建会议记录：再招一名测试，发布改到每周四。"},
            "said": ["我答应王总周五前把第三季度营收报表发给他", "跟小李说接口文档周三前给他"],
            "brief": "## 今天\n- 王总在等**第三季度营收报表**，你答应了周五前发。\n- 小李问接口文档，你说周三前给他。\n- 下载文件夹里有星河的合同草稿，可能要看一眼。",
            "talk": [
                ("这周有谁在等我回复？",
                 [("add_follow_up", {"text": "周五前把第三季度营收报表发给王总"}),
                  ("add_follow_up", {"text": "周三前把接口文档发给小李"})],
                 "有两位：\n\n- **王总**在等第三季度营收报表，你答应了周五前发。\n- **小李**问接口文档，你说周三前给他。\n\n都记成了跟进。\n\n依据：Agent 会话 2 条"),
                ("接口文档今天上午已经发给小李了",
                 [("close_follow_up", {"id": "周三前把接口文档发给小李", "why": "你说今天上午已经发给小李了。"})],
                 "关掉了给小李发接口文档那条跟进。王总的第三季度营收报表还开着。"),
                ("下周二到周四我在上海出差",
                 [("edit_page", {"page": time.strftime("%Y-%m-%d"), "kind": "journal", "add": [{"section": "发生了什么", "text": "说下周二到周四在上海出差"}]})],
                 "记下了。"),
                ("值班手册里的旧链接也找人修一下",
                 [("dispatch", {"goal": "修好值班手册里的失效链接，链接检查不再报错", "project": "handbook"})],
                 "写好了草稿，交给 handbook 项目的主控。你点头它就开工。"),
            ],
            "sessions": [
                ("codex", 9, ["给客户表加一列备注", "可以，提交吧。以后提交信息用英文"]),
                ("claude", 6, ["有几张发票的税额差一分钱，查一下", "每次都先写个能复现的测试，再动手改"]),
                ("codex", 4, ["对比一下这两家汇率服务，选一个", "以后先给结论，理由放后面"]),
                ("claude", 2, ["导出要不要也支持 Excel？财务的同事天天用 ledger 开票", "标准库能做的就别加依赖", "拿不准的先问我，别自己猜"]),
                ("codex", 1, ["导出按钮旁边那句说明太长了", "界面上的字都要短，一句话说完"]),
            ],
            "pages": [
                {"page": "ledger", "kind": "project", "add": [("现状", "财务的同事用它开票、算税", ["财务的同事天天用 ledger 开票"])]},
                {"page": "王总", "kind": "person", "add": [("和你的关系", "在等第三季度营收报表，你答应了周五前发", ["我答应王总周五前把第三季度营收报表发给他"])]},
                {"page": "小李", "kind": "person", "add": [("和你的关系", "照你的接口文档做对接", ["跟小李说接口文档周三前给他"])]},
                {"page": "我", "kind": "me", "summary": "在做 [[ledger]]，财务同事用的开票工具。", "add": [
                    ("身份与工作", "营收报给 [[王总]]，接口和 [[小李]] 一起做", ["我答应王总周五前把第三季度营收报表发给他", "跟小李说接口文档周三前给他"]),
                    ("做事的方式", "先给结论，再讲理由", ["以后先给结论，理由放后面"]),
                    ("做事的方式", "修缺陷先写能复现的测试，再改代码", ["每次都先写个能复现的测试，再动手改"]),
                    ("做事的方式", "拿不准的先问，不自己猜", ["拿不准的先问我，别自己猜"]),
                    ("偏好", "标准库能做的，不加新的依赖", ["标准库能做的就别加依赖"]),
                    ("偏好", "界面上的字要短，一句话说完", ["界面上的字都要短，一句话说完"]),
                    ("偏好", "提交信息用英文", ["以后提交信息用英文"])]},
            ],
            "source": "出处 {n}",
            "guide": {"title": "修好 docs/on-call.md 的链接",
                      "goal": "docs/on-call.md 里有两个链接打不开，改成现在的地址。做完的标准：链接检查通过。",
                      "said": "只动一个文件，交给 Claude Code。做完我自己跑一遍链接检查，再告诉你。",
                      "say": "两个链接都改成了现在的地址，链接检查通过。",
                      "report": "**值班手册的链接修好了，已经合并。** 失效的有两个。我自己跑了一遍链接检查，没有报错。"},
        },
    },
}


def goal_of(work):
    """What `dispatch` hands out: the title first, then what is wanted."""
    return f"{work['title']}\n{work['goal']}"


def content(t):
    """What the scripted agent says and writes (`content.json`, backend/testdata/fake_acp.py)."""
    subtasks = {}
    for tid, r in {**t["results"], **t["hand_results"]}.items():
        d = dict(r, files=FILES.get(tid, {}), tokens=TOKENS[tid], context=CONTEXT[tid], cost=COST[tid], seconds=SECONDS.get(tid, 2))
        command = d.pop("command", None)
        if command:
            d["commands"] = [{"title": command, "output": d.pop("output")}]
        subtasks[tid] = d
    critiques = {}
    for cid, r in t["critiques"].items():
        d = dict(r, tokens=TOKENS[cid], context=CONTEXT[cid], cost=COST[cid], seconds=SECONDS.get(cid, 2))
        d["commands"] = [{"title": d.pop("command"), "output": d.pop("output")}]
        critiques[cid] = d
    # The first critique stays at work until its session is pictured.
    critiques["C1"]["hold"] = "hold-C1"
    # The storefront's subtask asks before it pushes, and waits for the answer.
    subtasks["S1"] = {"files": FILES["S1"], "permission": "git push origin checkout-v2-flag", "tokens": TOKENS["S1"], "context": CONTEXT["S1"], "cost": COST["S1"]}
    a = t["project-hub"]
    paging, search, check = a["paging"], a["search"], a["check"]
    subtasks["M1"] = {"summary": a["currency"]["rates"], "files": FILES["M1"], "tokens": TOKENS["M1"], "context": CONTEXT["M1"], "cost": COST["M1"]}
    # Not over while the picture is taken.
    subtasks["M2"] = {"files": FILES["M2"], "commands": [{"title": "uv run pytest -q"}], "hold": "hold-M2", "tokens": TOKENS["M2"], "context": CONTEXT["M2"], "cost": COST["M2"]}

    def out(work, to):
        return ["dispatch", {"to": to, "goal": goal_of(work)}]

    def quoted(title):
        return f"“{title}”" if t["language"] == "en" else f"「{title}」"
    ran = [{"title": c, "output": o} for c, o in check["commands"]]
    guide, links = t["steward"]["guide"], {"title": "lychee docs", "output": "0 errors"}
    asked = next(args["goal"] for _, calls, _ in t["steward"]["talk"] for name, args in calls if name == "dispatch")
    chats = [
        # What came back names the work by its title, and the report on it follows once the stage has merged it.
        {"when": quoted(paging["title"]), "thought": check["thought"], "commands": ran, "hold": "merged-paging", "say": a["report"], "context": 31000, "seconds": 8},
        {"when": a["ask"], "thought": a["thought"], "commands": [{"title": a["look"][0], "output": a["look"][1]}],
         "calls": [out(paging, "claude"), out(search, "codex"), out(a["currency"], "dev")], "say": a["said"], "context": 24000, "seconds": 6},
        {"when": paging["goal"], "thought": paging["thought"], "files": {"ledger/paging.py": PAGING_NEW, "tests/test_paging.py": TEST_PAGING_PY},
         "commands": [{"title": "uv run pytest -q", "output": "43 passed in 3.4s"}], "commit": paging["title"], "say": paging["say"], "context": 19000, "hold": "go-paging", "seconds": 16},
        {"when": search["goal"], "thought": search["thought"], "files": {"ledger/customers.py": '"""Finding customers by name."""\n'},
         "commands": [{"title": "uv run pytest -q tests/test_customers.py"}], "hold": "hold-search", "say": search["title"], "context": 17000},
        {"when": quoted(guide["title"]), "commands": [links, ran[1]], "hold": "merged-guide", "say": guide["report"], "context": 21000, "seconds": 4},
        {"when": asked, "commands": [links], "calls": [out(guide, "claude")],
         "say": guide["said"], "context": 18000, "seconds": 4},
        {"when": guide["goal"], "files": FILES["guide"], "commands": [links], "commit": guide["title"], "say": guide["say"], "context": 15000,
         "hold": "go-guide", "seconds": 6},
    ]
    return {
        "chats": chats,
        "subtasks": subtasks,
        "critiques": {t["goal"]: critiques},
        "goals": {
            t["old_goal"]: {"key": "old", "report": t["old_report"], "tokens": 14200, "cost": 0.08},
            t["goal"]: {"key": "main", "report": t["report"], "tokens": 23800, "cost": 0.14, "context": 37000},
            t["hand_goal"]: {"key": "hand", "report": t["hand_report"], "tokens": 8600, "cost": 0.05},
            a["currency"]["title"]: {"key": "currency", "report": "", "tokens": 12000, "cost": 0.07},
        },
        "loops": {prompt.splitlines()[0]: reply for _, prompt, _, reply in t["loops"]},
        "loop_title": "Loop",
        "loop_default": t["loops"][0][3],
    }


def steward_setup(api, t, lines):
    """The steward set up on the demonstration data, its lines file written to `lines`: a folder
    and Agent sessions to read, today's brief, and what it answers to each of the three exchanges
    (noting follow-ups, closing one, adding a line to the wiki)."""
    a = t["steward"]
    folder = os.path.join(BASE, "host", a["folder"])
    os.makedirs(folder)
    for name, text in a["files"].items():
        with open(os.path.join(folder, name), "w") as f:
            f.write(text)
    projects = os.path.join(BASE, "host", ".claude", "projects", "-work-ledger")
    os.makedirs(projects)
    with open(os.path.join(projects, "s1.jsonl"), "w") as f:
        for said in a["said"]:
            f.write(json.dumps({"type": "user", "cwd": "/work/ledger", "message": {"role": "user", "content": said}}, ensure_ascii=False) + "\n")
    api("PUT", "/api/steward/settings", {"api": "anthropic", "baseUrl": "https://api.anthropic.com", "model": "claude-haiku-5-5", "key": "demo-not-a-key"})
    api("POST", "/api/steward/consent", {"agree": True})
    api("POST", "/api/steward/sources", {"kind": "folder", "path": folder})
    api("POST", "/api/steward/sources", {"kind": "sessions"})
    # The brief's prompt is in the language the Mac app gives agents.
    script = [{"when": when, "say": a["brief"]} for when in ("写今天的简报", "Write today's brief")]
    for said, calls, reply in a["talk"]:
        script.append({"when": said, "say": reply,
                       "calls": [[name, args] for name, args in calls]})
    with open(lines, "w") as f:
        json.dump(script, f, ensure_ascii=False)
    api("POST", "/api/steward/brief", None, 120)


def steward_wiki(api, t, lines, home):
    """The steward's wiki, once `steward_setup` ran: the sessions with Codex and Claude Code the
    person had on the days before, collected, and the look that writes the pages from them. What it
    may cite and where, Janus checks as it does a model's (`edit_page`). What the button of the
    last source on the person's own page is called."""
    a, host = t["steward"], os.path.join(BASE, "host")
    claude, codex = os.path.join(host, ".claude", "projects"), os.path.join(host, ".codex", "sessions")
    for n, (agent, ago, said) in enumerate(a["sessions"]):
        at = time.localtime(time.time() - ago * 86400)
        at = time.mktime((at.tm_year, at.tm_mon, at.tm_mday, 10 + n, 12 + 7 * n, 0, 0, 0, -1))
        if agent == "codex":
            rows = [{"type": "session_meta", "payload": {"id": f"c{n}", "cwd": "/work/ledger", "source": "cli"}}]
            rows += [{"type": "event_msg", "payload": {"type": "user_message", "message": text}} for text in said]
            day = time.localtime(at)
            path = os.path.join(codex, time.strftime("%Y", day), time.strftime("%m", day), time.strftime("%d", day),
                                time.strftime("rollout-%Y-%m-%dT%H-%M-%S", day) + f"-c{n}.jsonl")
        else:
            rows = [{"type": "user", "cwd": "/work/ledger", "message": {"role": "user", "content": text}} for text in said]
            path = os.path.join(claude, "-work-ledger", f"w{n}.jsonl")
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w") as f:
            f.writelines(json.dumps(r, ensure_ascii=False) + "\n" for r in rows)
        os.utime(path, (at, at))
    source = next(s for s in api("GET", "/api/steward")["sources"] if s["kind"] == "sessions")["id"]
    api("PUT", f"/api/steward/sources/{source}", {"records": [{"of": "claude", "path": claude}, {"of": "codex", "path": codex}]})
    api("POST", "/api/steward/collect", None, 60)
    with contextlib.closing(sqlite3.connect(home_db(home))) as db:
        items = db.execute("SELECT id, body FROM steward_items").fetchall()

    def cited(quote):
        item = next((i for i, body in items if quote in body), None)
        if not item:
            raise Failure(f"没有收进来的条目里有「{quote}」")
        return {"item": item, "quote": quote}
    calls = [["edit_page", {**page, "add": [{"section": s, "text": text, "refs": [cited(q) for q in quotes]} for s, text, quotes in page["add"]]}]
             for page in a["pages"]]
    # What came in before this look has to be read in it before it is cited.
    calls[:0] = [["read_item", {"id": i}] for i, _ in items]
    with open(lines) as f:
        script = json.load(f)
    # The look's prompt too is in the language the Mac app gives agents.
    script[:0] = [{"when": when, "say": "", "calls": calls} for when in ("归纳新收进的内容", "Look over what came in")]
    with open(lines, "w") as f:
        json.dump(script, f, ensure_ascii=False)
    api("POST", "/api/steward/organize")
    me = a["pages"][-1]

    def written():
        page = api("GET", "/api/steward/wiki/page?name=" + urllib.parse.quote(me["page"])) if api("GET", "/api/steward")["wiki"]["me"] else None
        return page and sum(len(i["refs"]) > 0 for s in page["sections"] for i in s["items"]) == len(me["add"])
    wait(written, "管家写好了「我」页，每条都有出处", 60)
    page = api("GET", "/api/steward/wiki/page?name=" + urllib.parse.quote(me["page"]))
    return a["source"].format(n=max(r["n"] for s in page["sections"] for i in s["items"] for r in i["refs"]))


class Stage:
    """The demonstration data of one language on a scratch Janus home under `BASE`: a server,
    the scripted agent, two agents, the default digital employees bound to them, a preset and three projects.
    A context manager; leaving it quits the app and stops the server. The screenshots and the
    demonstration video (video.py) stage the same world and differ in what they picture."""

    def __init__(self, lang, server_bin, app_bin, node, raw):
        self.lang, self.t, self.app_bin, self.node, self.raw = lang, TEXTS[lang], app_bin, node, raw
        if os.path.exists(BASE):
            if not os.path.exists(MARK):
                raise Failure(f"{BASE} 已经存在，而且不是这个脚本留下的；先把它移走")
            shutil.rmtree(BASE)
        self.home, host, self.logs = (os.path.join(BASE, d) for d in ("janus", "host", "logs"))
        for d in (self.home, host, self.logs):
            os.makedirs(d)
        open(MARK, "w").close()
        stand_in_runtimes(self.home, sys.executable)
        self.lines = os.path.join(BASE, "steward-lines.json")
        stand_in_sidecar(self.home, sys.executable, self.lines)
        self.addr = free_addr()
        env = {"JANUS_NODE": node, "npm_config_registry": Registry().url, "JANUS_MAX_RUNNING_RUNS": "32"}
        self.server = Server(server_bin, self.home, os.path.join(self.logs, "janus.log"), addr=self.addr, env=env, host_home=host)
        self.app = None

    def __enter__(self):
        try:
            self.server.start()
            self._projects()
        except BaseException:
            self.server.stop()
            raise
        return self

    def __exit__(self, *_):
        if self.app:
            self.app.quit()
        self.server.stop()

    def _projects(self):
        t = self.t
        # The app tells the service its language when it opens; the work before that is in it too.
        self.api("PUT", "/api/language", {"language": "en" if t["language"] == "en" else "zh"})
        self.fake = Fake(os.path.join(BASE, "agent"))
        given = content(t)
        self.fake.touch("content.json", json.dumps(given, ensure_ascii=False))
        self.fake.script({tid: ["content"] for tid in [*given["subtasks"], *t["critiques"]]})
        # Agents, checked the way Settings does; the default digital employees, bound to them.
        envtext = f"FAKE_DIR={self.fake.dir}"
        self.api("POST", "/api/setup/agents", {"id": "codex", "kind": "codex", "name": "Codex", "auth": "apikey", "apiKey": "sk-demo-not-a-key", "envText": envtext})
        self.api("POST", "/api/setup/agents", {"id": "claude", "kind": "claude", "name": "Claude Code", "auth": "apikey",
                                               "envText": envtext + "\nexport ANTHROPIC_AUTH_TOKEN=demo-not-a-token"})
        for c in ("codex", "claude"):
            self.api("POST", f"/api/agents/{c}/check")
        wait(lambda: all(c.get("phase") == "ok" for c in self.api("GET", "/api/setup")["agents"]), "两个 Agent 的配置检查通过", 90)
        employees = {r["id"]: r for r in self.api("GET", "/api/setup")["employees"]}
        for rid, agent in (("zhang-yiming", "codex"), ("qiu-bojun", "claude"), ("lei-jun", "codex")):
            r = dict(employees[rid], agent=agent, lead=rid == "zhang-yiming")
            r["duty"] = t["duties"].get(rid, r["duty"])
            self.api("POST", "/api/setup/employees", r)
        # Who takes the work of a project, from the person and from the steward.
        self.api("POST", "/api/setup/employees", dict(employees["project-hub"], agent="claude", duty=t["project-hub"]["duty"] or employees["project-hub"]["duty"]))
        lead = {"employee": "zhang-yiming"}
        self.api("POST", "/api/setup/presets", {"id": "dev", "name": t["preset"], "lead": lead,
                                                "seats": [lead, {"employee": "qiu-bojun", "clones": 2}, {"employee": "lei-jun"}]})
        for name, files, shared_context, who in (("ledger", LEDGER_FILES, t["shared_context"], {"agent": "codex"}),
                                                 ("storefront", {"README.md": "# storefront\n", "config/flags.yaml": "{}\n"}, "", {"agent": "codex"}),
                                                 ("handbook", {"README.md": "# handbook\n", "docs/onboarding.md": "# Onboarding\n", "docs/on-call.md": "# On call\n"}, "", {"agent": "claude"})):
            # The pictures show the memories the demo keeps, not a first consolidation from the commits.
            self.api("POST", "/api/setup/projects", {"id": name, "name": name, "path": git_repo(os.path.join(BASE, name), files),
                                                     "who": who, "sharedContext": shared_context, "readCommits": False})

    def api(self, method, path, body=None, timeout=30):
        return http(self.addr, method, path, body, timeout)

    def events(self, run):
        return self.api("GET", f"/api/runs/{run}")["events"]

    def start(self, project, goal):
        run = self.api("POST", "/api/start", {"text": goal, "project": project, "who": {"preset": "dev"}})["id"]
        self.fake.wait_call("goal " + goal, 90)
        return run

    def lead(self, run, tool, args):
        text, err = self.fake.board(run, "lead", 90).call(tool, args)
        if err:
            raise Failure(f"{tool} 被拒绝：{text}")

    def done(self, run, *subtasks):
        return {e.get("subtask") for e in self.events(run) if e["type"] == "subtask.succeeded"} >= set(subtasks)

    def working(self, run, *subtasks):
        return {e.get("subtask") for e in self.events(run) if e["type"] == "tool.started"} >= set(subtasks)

    def deliver(self, run, key):
        self.fake.touch("go-" + key)
        wait(lambda: any(e["type"] == "run.delivered" for e in self.events(run)), f"{key} 交付", 120)

    def history(self):
        """What the other projects have going: a delivery seen in the ledger's history, the handbook's
        delivery with nothing to look at, and the storefront's approval and question from the lead,
        both waiting for the person (its run is `self.store`)."""
        t = self.t
        old = self.start("ledger", t["old_goal"])
        self.deliver(old, "old")
        self.api("POST", "/api/inbox/marks", {"key": f"{old}/delivered-1", "ignored": True})
        hand = self.start("handbook", t["hand_goal"])
        self.lead(hand, "orchestrate", {"subtasks": t["hand_subtasks"]})
        wait(lambda: self.done(hand, "H1", "H2"), "handbook 的子任务完成", 120)
        self.deliver(hand, "hand")
        self.store = self.start("storefront", t["store_goal"])
        self.lead(self.store, "orchestrate", {"subtasks": [t["store_subtask"]]})
        self.lead(self.store, "ask", t["store_ask"])
        wait(lambda: any(e["type"] == "approval.requested" for e in self.events(self.store)), "storefront 的审批请求", 90)

    def loops(self):
        """Two Loops in the ledger project; the first has dispatched a run that is at work."""
        for i, (name, prompt, cron, _) in enumerate(self.t["loops"]):
            made = self.api("POST", "/api/projects/ledger/loops", {"name": name, "prompt": prompt, "schedule": {"cron": cron}, "wakeNow": True})
            if i == 0:
                self.lead(made["solo"], "dispatch", {"goal": self.t["dispatch"], "to": "dev"})

    def project_hub(self):
        """A chat with the project hub in the ledger: three pieces of work handed out, one checked and
        merged, two under way. Its id, and the merged piece's."""
        a = self.t["project-hub"]
        chat = self.api("POST", "/api/start", {"text": a["ask"], "project": "ledger", "who": {"employee": "project-hub"}})["id"]

        wait(lambda: self.handed(chat, a["currency"]["title"]), "三件活都派出去", 90)
        team = self.handed(chat, a["currency"]["title"])["id"]
        self.fake.wait_call("goal " + a["currency"]["title"], 90)
        self.lead(team, "orchestrate", {"subtasks": a["currency"]["subtasks"]})
        wait(lambda: self.working(team, "M2"), "团队在做第二个子任务", 120)
        wait(lambda: self.said(chat, a["said"]), "项目主控说派出去了", 60)
        return chat, self.taken_back(chat, "ledger", "paging", a["paging"], a["report"])

    def handed(self, chat, title):
        """The work called `title` that `chat` has handed out, as its page lists it."""
        page = self.api("GET", f"/api/solos/{chat}/view?lang={self.lang}")["page"]
        return next((i for i in (page["dispatched"] or {"items": []})["items"] if i["title"] == title), None)

    def said(self, chat, text):
        return any(e["type"] == "member.message" and text in e["data"].get("text", "") for e in self.api("GET", f"/api/solos/{chat}")["events"])

    def taken_back(self, chat, project, key, work, report):
        """The Agent's piece `work`, held at `go-<key>`, done, merged into `project` as the project hub in
        `chat` does, forward to the copy's commit once it has looked, and reported on. Its id."""
        done = self.handed(chat, work["title"])["id"]
        self.fake.touch("go-" + key)
        # It commits before it says it is done.
        wait(lambda: self.said(done, work["say"]), "派出的活做完并提交", 60)
        copy = self.api("GET", f"/api/solos/{done}/view?lang={self.lang}")["run"]["workdir"]
        # Before its turn began it would be somebody else's merge.
        self.fake.wait_call("held at merged-" + key, 60)
        made = run(["git", "-C", copy, "rev-parse", "HEAD"], capture_output=True, text=True).stdout.strip()
        run(["git", "-C", os.path.join(BASE, project), "merge", "-q", "--ff-only", made])
        self.fake.touch("merged-" + key)
        wait(lambda: self.said(chat, report), "项目主控汇报做完的活", 60)
        return done

    def open_app(self):
        """The app on this home, as the person sees it: an ordinary window, with the translucent
        fills a test's quiet, transparent window cannot give (QuietWindows)."""
        self.app = App(self.app_bin, self.home, self.addr, self.raw, os.path.join(self.logs, "app.log"),
                       settings={"janus.language": self.t["language"]}, env={"JANUS_E2E_VISIBLE": "1"})
        self.app.ready()
        # The window keeps the size of its last launch. Wide enough for the run page's side panel.
        self.app.do("size 1280x800")
        return self.app

    def picture(self, name, *commands, settle=1.0, source=None):
        """The window after `commands`, in the dark and the light appearance: `<name>-dark.png`
        and `<name>-light.png` in `raw`; `source` is the button a click then opens a source of a wiki page with: `…-source.png` is its popover as it is
        on screen, and `…-over.png` the window with it, in which the app cannot draw the popover's edge;
        `publish` puts them together (`with_source`). With its title bar and toolbar, drawn by the app itself:
        the window server's picture needs Screen Recording, and without it `shot` falls back to the
        content alone, the toolbar's page switcher lost."""
        for look in ("dark", "light"):
            self.app.do(f"appearance {look}", *commands)
            time.sleep(settle)
            self.app.do(f"shot-frame {name}-{look}")
            if source:
                self.app.do(f"click {source}")
                time.sleep(settle)
                self.app.do(f"shot {name}-{look}-source", f"shot-frame {name}-{look}-over")


def stage(lang, server_bin, app_bin, node, raw):
    """Stage the data for `lang` on a scratch Janus home and picture the pages into `raw`."""
    t = TEXTS[lang]
    with Stage(lang, server_bin, app_bin, node, raw) as s:
        s.history()
        app = s.open_app()

        def shoot(page, *commands):
            app.do("reload", *commands)
            time.sleep(1.5)
            s.picture(f"{page}-{lang}", *commands)
            say(f"  {lang}：{page}")

        # The main run: whoever critiques the endpoint is pictured at work, then it is delivered.
        main_run = s.start("ledger", t["goal"])
        s.lead(main_run, "orchestrate", {"subtasks": t["subtasks"]})
        for memory in t["memories"]:
            s.lead(main_run, "remember", memory)
        wait(lambda: s.done(main_run, "T2"), "T2 完成", 180)
        wait(lambda: s.working(main_run, "C1"), "C1 在挑错", 120)
        time.sleep(2)
        shoot("session", f"open run:{main_run}", "page subtask:C1")
        s.fake.touch("hold-C1")
        wait(lambda: s.done(main_run, "C2", "T3"), "T2 改好，T3 完成", 180)
        # A decision the lead hands the person, still open at delivery: the review lists it first.
        s.lead(main_run, "ask", t["ask"])
        s.deliver(main_run, "main")

        s.loops()
        time.sleep(3)

        # Opened at the end of the conversation, which is the delivery card.
        # Taller than the others, for the whole card.
        app.do("size 1280x930")
        shoot("delivery", f"open run:{main_run}", "page plan")
        app.do("size 1280x800")
        shoot("project", "open project:ledger")
        shoot("start", "open start:ledger", 'start-who {"preset":"dev"}')
        # Its page was open, so the delivery has been seen: back in the inbox for the picture.
        s.api("POST", "/api/inbox/marks", {"key": f"{main_run}/delivered-1"})
        shoot("inbox", "open inbox")

        steward_setup(s.api, t, s.lines)
        for said, _, _ in t["steward"]["talk"]:
            s.api("POST", "/api/steward/messages", {"text": said}, 120)
        shoot("steward", "open steward", "steward-tab today")

        # The person's own page in its wiki, given the whole page, a source open: where the steward has it from.
        source = steward_wiki(s.api, t, s.lines, s.home)
        app.do("size 1120x760", "steward-full")
        s.picture(f"steward-wiki-{lang}", "reload", "open steward", "steward-tab today", "steward-tab wiki",
                  f"steward-wiki-open {t['steward']['pages'][-1]['page']}", settle=2.0, source=source)
        app.do("steward-full")
        say(f"  {lang}：steward-wiki")

        # Taller still than the delivery: from what the person said to the report, none of it cut off at
        # the top. Its work is listed in the sidebar too, and the finished piece is open beside it.
        chat, done = s.project_hub()
        app.do("size 1280x1070", "reload", f"open solo:{chat}", f"sidebar under {chat}", f"page work:{done}")
        # Its scroll bar shows for a moment after the page took its size.
        time.sleep(3)
        s.picture(f"project-hub-{lang}")
        say(f"  {lang}：project-hub")


def with_source(raw, name):
    """The window `name` of `raw` with the popover of a source over it where it opened, its shadow and hairline drawn
    here: the window server adds them, and its picture of the popover has neither."""
    def magick(*args):
        done = subprocess.run(["magick", *args], cwd=raw, capture_output=True, text=True)
        if done.returncode != 0:
            raise Failure(f"magick 处理 {name} 失败：{done.stderr.strip()[-400:]}")
        return done.stdout.strip()
    popover, over, laid = f"{name}-source.png", f"{name}-over.png", f"{name}-laid.png"
    width, height = map(int, magick("identify", "-format", "%w %h", popover).split())
    # The number it opens from may look different too, right above it: the bottom edge is the popover's.
    changed = magick(f"{name}.png", over, "-alpha", "off", "-compose", "difference", "-composite", "-threshold", "0", "-trim", "-format", "%w %h %X %Y", "info:")
    wide, tall, x, y = map(int, changed.split())
    if wide != width or tall < height:
        # `shot` takes the whole window when no popover is open.
        raise Failure(f"{name}：没有点开出处，或者点开时页面别处也变了；先重拍；还不行，看 -over.png 和没点开时差在哪")
    magick(f"{name}.png", "(", popover, "(", "+clone", "-background", "black", "-shadow", "28x16+0+8", ")", "+swap",
           "(", "-clone", "1", "-alpha", "extract", "-morphology", "EdgeIn", "Diamond", "-background", "gray50", "-alpha", "shape",
           "-channel", "A", "-evaluate", "multiply", "0.4", "+channel", ")",
           "-background", "none", "-layers", "merge", "+repage", ")",
           "-geometry", f"+{x - 32}+{y + tall - height - 24}", "-composite", laid)
    return laid


def publish(raw, out, lang):
    """The pictures of `lang` in `raw`, converted to sRGB and made small, into `out`."""
    behind = []
    for page in PAGES:
        for look in ("light", "dark"):
            name = f"{page}-{lang}-{look}.png"
            # A capture of the window that came back tiny (seen once: 98×66) would be published as
            # a broken picture: stop instead, and take the pictures again.
            size = subprocess.run(["magick", "identify", "-format", "%w", os.path.join(raw, name)], capture_output=True, text=True).stdout.strip()
            if not size.isdigit() or int(size) < 1000:
                raise Failure(f"{name} 只有 {size or '?'} 像素宽，窗口没有截下来；重跑 just screenshots")
            # The close button is red only in the window in front.
            red, green = map(float, subprocess.run(["magick", os.path.join(raw, name), "-format", "%[fx:p{31,28}.r] %[fx:p{31,28}.g]", "info:"], capture_output=True, text=True).stdout.split())
            if red - green < 0.3:
                behind.append(name)
            taken = with_source(raw, name.removesuffix(".png")) if os.path.exists(os.path.join(raw, name.replace(".png", "-source.png"))) else name
            cmd = ["magick", os.path.join(raw, taken), "-profile", SRGB]
            cmd += ["-strip", "-dither", "None", "-colors", "256"]
            done = subprocess.run(cmd + ["-define", "png:compression-level=9", os.path.join(out, name)], capture_output=True, text=True)
            if done.returncode != 0:
                raise Failure(f"magick 处理 {name} 失败：{done.stderr.strip()[-400:]}")
    if behind:
        say(f"! 这些图里窗口不在最前，标题栏的按钮是灰的；屏幕解锁后别动电脑，重拍一遍：{'、'.join(behind)}")


def each_language(langs, keep, do):
    """Build the service and the app, then `do(lang, server_bin,
    app_bin, node)` for each of `langs` (all when empty). `BASE` is removed after, unless `keep`."""
    server_bin, app_bin, node = build(False)
    try:
        for lang in langs or sorted(TEXTS):
            say(f"\n== {lang}")
            do(lang, server_bin, app_bin, node)
    except Failure as e:
        sys.exit(f"\n✗ {e}")
    finally:
        if not keep and os.path.exists(MARK):
            shutil.rmtree(BASE, ignore_errors=True)


def in_machine(script, langs, finish):
    """`script` (this one, or video.py) run in the virtual machine on what is built here, for each of `langs`,
    then `finish(raw, lang)` here with the pictures as the app drew them."""
    with vm.machine() as machine, tempfile.TemporaryDirectory(prefix="janus-shots-") as tmp:
        server_bin, app_bin, _ = build(False)
        machine.push("screenshots", {**server_files(server_bin), **app_files(app_bin)})
        env = {SERVER_BUILT: vm.guest_dir("screenshots", "bin", "janus"), APP_BUILT: vm.guest_dir("screenshots", "app", "Janus")}
        chosen = [x for lang in langs for x in ("--lang", lang)]
        code = machine.run_test("screenshots", [f"{vm.CLT}/usr/bin/python3", "-I", os.path.relpath(script, ROOT), *chosen], env, tmp)
        if code:
            raise Failure(f"虚拟机里没有拍完（{code}）")
        for lang in langs:
            finish(os.path.join(tmp, lang), lang)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--lang", action="append", choices=sorted(TEXTS), help="only these languages (repeatable)")
    p.add_argument("--out", default=os.path.join(ROOT, "docs", "assets", "screenshots"), help="where the pictures go")
    p.add_argument("--vm", action="store_true", help="in the tests' virtual machine, not on this Mac's screen")
    p.add_argument("--keep", action="store_true", help=f"keep {BASE} (the last language's home, projects and logs)")
    a = p.parse_args()
    if vm.GUEST in os.environ:
        # `in_machine` takes the pictures out as the app drew them.
        def shoot(lang, server_bin, app_bin, node):
            stage(lang, server_bin, app_bin, node, os.path.join(os.environ[SCRATCH], lang))
        return each_language(a.lang, a.keep, shoot)
    if not shutil.which("magick"):
        sys.exit("需要 ImageMagick（brew install imagemagick）：截图用它转成 sRGB 并压缩")
    out = os.path.abspath(a.out)
    os.makedirs(out, exist_ok=True)

    def do(lang, server_bin, app_bin, node):
        raw = os.path.join(BASE, "shots")
        stage(lang, server_bin, app_bin, node, raw)
        publish(raw, out, lang)
    if a.vm:
        try:
            in_machine(os.path.abspath(__file__), a.lang or sorted(TEXTS), lambda raw, lang: publish(raw, out, lang))
        except Failure as e:
            sys.exit(f"\n✗ {e}")
    else:
        each_language(a.lang, a.keep, do)
    say(f"\n截图在 {out}；提交前逐张看一遍")


if __name__ == "__main__":
    main()
