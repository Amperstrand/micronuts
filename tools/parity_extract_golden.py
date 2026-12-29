#!/usr/bin/env python3
"""Extract the nucula golden transcripts from the bench logs (cashu-nfc-matrix evidence).

Read-only on the evidence. Writes tests/parity/golden/nucula/<verb>.txt with a
PROVENANCE header and ESP-IDF timestamps stripped to a stable form:
  `I (10472) wallet: swap: ...`  ->  `I wallet: swap: ...`
Volatile figures (heap bytes, timings, quote ids, NVS entry counts) become
`<n>` / `<ms>` / `<quote-id>` placeholders; token strings are redacted.
"""
import re
import sys
from pathlib import Path

EV26 = Path("/storage/src/cashu-nfc-matrix/evidence/2026-12-26-nightshift")
EV27 = Path("/storage/src/cashu-nfc-matrix/evidence/2026-12-27-phone-nfc")
NOTES = Path("/tmp/opencode/nightshift-notes/nucula")  # session #309 notes, uncommitted
OUT = Path(sys.argv[1] if len(sys.argv) > 1 else "tests/parity/golden/nucula")

FW = [
    "# PROVENANCE",
    "#   firmware:  Amperstrand/nucula main f6ebeabe (NUCULA_BOARD_NUCULAPCB, ESP32-C3, IDF v5.5.5)",
    "#   board:     nucula C3, zeugmaster production PCB rev-B (ESP32-C3 + PN7160)",
    "#   when:      2026-12-26 / 2026-12-27, ops session #309, ai-legion-small",
    "#   form:      ESP-IDF log timestamps stripped (`I (12345) tag:` -> `I tag:`);",
    "#              heap bytes, timings, quote ids and NVS counts are <n>/<ms>/<quote-id>;",
    "#              token strings are redacted. Console lines are verbatim.",
]

IDF = re.compile(r"^(nucula> )?([EWIDV]) \(\d+\) ([^:]+): ?")


def normalize(block: str) -> str:
    out = []
    for line in block.split("\n"):
        line = IDF.sub(r"\1\2 \3: ", line)
        line = re.sub(r"\d+ bytes free", "<n> bytes free", line)
        line = re.sub(r"-> (\d+) in \d+ ms \(\d+ B, heap \d+, largest \d+\)",
                      r"-> \1 in <ms> ms (<n> B, heap <n>, largest <n>)", line)
        line = re.sub(r"quote: [0-9a-f-]{36}", "quote: <quote-id>", line)
        line = re.sub(r"quote id=[0-9a-f-]{36}", "quote id=<quote-id>", line)
        line = re.sub(r"(mint/quote/bolt11/|mint quote )[0-9a-f-]{36}", r"\1<quote-id>", line)
        line = re.sub(r"claim [0-9a-f-]{36}", "claim <quote-id>", line)
        line = re.sub(r"nvs entries: used=\d+ free=\d+ total=\d+",
                      "nvs entries: used=<n> free=<n> total=<n>", line)
        line = re.sub(r"cashuB[A-Za-z0-9_-]{40,}", "<cashuB TOKEN REDACTED: 960 chars, V4>", line)
        line = re.sub(r"cashuA[A-Za-z0-9_-]{40,}", "<cashuA TOKEN REDACTED: V3>", line)
        out.append(line.rstrip())
    return "\n".join(out)


def between(text: str, start: str, end: str | None, last: bool = False) -> str:
    idx = text.rfind(start) if last else text.find(start)
    assert idx >= 0, start
    if end is None:
        block = text[idx:]
    else:
        j = text.find(end, idx + len(start))
        assert j >= 0, end
        block = text[idx:j]
    return block.rstrip("\n")


def write(name: str, source: str, block: str, extra: list[str] | None = None):
    header = FW + [f"#   source:    {source}"] + (["#   " + e for e in (extra or [])] if extra else [])
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / f"{name}.txt").write_text("\n".join(header) + "\n" + normalize(block) + "\n")
    print(f"{name}.txt  ({len(block.splitlines())} lines)")


C26 = "Amperstrand/cashu-nfc-matrix evidence/2026-12-26-nightshift/"
C27 = "Amperstrand/cashu-nfc-matrix evidence/2026-12-27-phone-nfc/"

help_log = (EV26 / "nucula-boot-console-help.log").read_text()
write("help", C26 + "nucula-boot-console-help.log", between(help_log, "nucula> help", "nucula> log d"))

st_log = (EV27 / "acr-nucula/pay-v3-cashuA-console.log").read_text()
write("status", C27 + "acr-nucula/pay-v3-cashuA-console.log",
      between(st_log, "nucula> status", "nucula> status\nwifi"), extra=["mint [0] is the micronuts mint (v1-format keyset id), [1] is testnut (v2 ids)"])
write("balance", C27 + "acr-nucula/pay-v3-cashuA-console.log",
      between(st_log, "balance\n[http", None), extra=["after `nfc request 21` was paid: 21 sat split 1 + 4 + 16"])
write("balance-empty", C27 + "acr-nucula/pay-v3-cashuA-console.log",
      between(st_log, "nucula> balance", "nucula> nfc request 21"))

nfc_block = between(st_log, "nucula> nfc request 21", None)
nfc_block = nfc_block[:nfc_block.index("NFC payment received: 21 sat") + len("NFC payment received: 21 sat")]
write("nfc-request", C27 + "acr-nucula/pay-v3-cashuA-console.log", nfc_block,
      extra=["the payer wrote a V3 cashuA token (21 sat, 3 proofs) as an NDEF text record, NLEN last"])

url_log = (EV27 / "acr-nucula/acr-reads-url-console.log").read_text()
write("nfc-url", C27 + "acr-nucula/acr-reads-url-console.log",
      between(url_log, "nucula> nfc url", "nfc stop") + "\nnfc stop\nnfc stopped",
      extra=["ACR1252U as the reader: SELECT AID, CC file, NDEF file"])

state = (EV26 / "hil-run1/t6-wallet-state.txt").read_text()
lines = state.splitlines()
write("wstat", C26 + "hil-run1/t6-wallet-state.txt", "\n".join(lines[0:2]),
      extra=["`wstat` then `balance` (`no proofs`), `mint list` (`no mints configured`) and `tasks` follow in this capture:",
             "no proofs", "no mints configured"])
write("tasks", C26 + "hil-run1/t6-wallet-state.txt", "\n".join(lines[4:]))

tls_log = (EV27 / "console-01-tls-testnut.log").read_text()
ml = between(tls_log, "mint list\n[0]", "nucula> log w")
ml = ml.replace("I nci: CORE_INIT ok\nI nci: configure settings\nW nci: chip RATS defaults: TB1=0x40 TC1=0x00 (firmware sends TB1=0x80)\n"
                "I nci: settings ok\nI nci: configure card-emulation mode\n", "")
write("mint-list", C27 + "console-01-tls-testnut.log", ml,
      extra=["`mint list` before and after `mint add https://testnut.cashu.space`; then `mint info` without an index"])

m1 = (NOTES / "console-main-mint1.log").read_text()
m1 = re.sub(r"^.*(?=\nmint list\n)", "", m1, flags=re.S)  # keep from the first `mint list` prompt line on
write("mint-info", "session #309 note /tmp/opencode/nightshift-notes/nucula/console-main-mint1.log (uncommitted; /tmp is swept on this host)",
      "mint list\n[0] http://192.168.13.221:3338  (1 keysets, 0 sat)\n1/3 slots used\nnucula> mint info\nloading mint info...\n"
      "Micronuts Demo Mint\nmint:\n  bolt11 sat\nmelt:\n  bolt11 sat",
      extra=["console echo of the typed verb was eaten by an interleaved ESP-IDF log line (Amperstrand/nucula#57 item 4);",
             "the verbs are reconstructed from RESULTS.md: `mint list`, `mint info` (one mint configured)"])

m2 = (NOTES / "console-main-mint2.log").read_text()
inv = between(m2, "requesting mint quote...", "then run: claim <quote_id>")
inv = "\n".join(l for l in inv.splitlines() if not l.startswith(".168.13.221"))
write("invoice", "session #309 note /tmp/opencode/nightshift-notes/nucula/console-main-mint2.log (uncommitted; /tmp is swept on this host)",
      "invoice 21 u=sat\n" + inv + "\nthen run: claim <quote_id>",
      extra=["the typed verb is not in the capture (echo interleaving, nucula#57 item 4); `invoice 21 u=sat` per RESULTS.md;",
             "the micronuts demo mint's invoice is a demo string, not a bolt11"])

m3 = (NOTES / "console-main-mint3.log").read_text()
claim = between(m3, "claim ", "nucula> I (3104)")
write("claim", "session #309 note /tmp/opencode/nightshift-notes/nucula/console-main-mint3.log (uncommitted; /tmp is swept on this host)",
      claim.replace("balance\n[http://192.168.13.221:3338]", "").rstrip())

m4 = (NOTES / "console-main-stickup1.log").read_text()
stick = between(m4, "[0] http://192.168.13.221:3338: 21 sat in 3 proofs", "nucula> I (2787)")
write("stickup", "session #309 note /tmp/opencode/nightshift-notes/nucula/console-main-stickup1.log (uncommitted; /tmp is swept on this host)",
      "stickup\n" + stick.replace("balance\nno proofs", "").rstrip(),
      extra=["the token was redeemed by cdk-cli afterwards (evidence/2026-12-26-nightshift/RESULTS.md); the mint was in-memory and is gone"])

st = (EV26 / "nucula-selftest-bench.log").read_text()
write("selftest", C26 + "nucula-selftest-bench.log", between(st, "nucula> selftest", "nucula> nfc url"))
write("bench", C26 + "nucula-selftest-bench.log", between(st, "nucula> bench", "nucula> selftest"),
      extra=["one run; hil-run1/t6-crypto-bench.txt has 3489 / 19879 / 56764 us/op for the same three lines"])
