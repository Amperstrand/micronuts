# Parity, the behaviour half — nucula's golden transcripts and how this will be CI-tested

`docs/PARITY.md` is the capability overview (what each side has). This file is the
behaviour-spec skeleton: the nucula board's own words, copied verbatim, and the legs
that will hold micronuts to them. The contract is the owner's (2026-12-27): long term
the same functionality, features and behaviour; micronuts may have more.

## The golden transcripts

`tests/parity/golden/nucula/<verb>.txt` are console captures of the C firmware
`Amperstrand/nucula` `main` `f6ebeabe` on the zeugmaster PCB (`NUCULA_BOARD_NUCULAPCB`,
ESP32-C3 + PN7160, IDF v5.5.5), 2026-12-26/27, ops session #309. Each file opens with a
`PROVENANCE` header naming its source. Form: ESP-IDF timestamps are stripped
(`I (10472) wallet:` → `I wallet:`); heap bytes, timings, quote ids and NVS entry counts are
`<n>` / `<ms>` / `<quote-id>`; token strings are redacted. Console lines are verbatim —
including the defect where the echo of a typed verb interleaves with a log line
(Amperstrand/nucula#57 item 4; `invoice` and `stickup` were reconstructed from the typed
verb where the capture lost it, and say so in their header).

Sources, read-only: `Amperstrand/cashu-nfc-matrix` `evidence/2026-12-26-nightshift/`
(`nucula-boot-console-help.log`, `nucula-selftest-bench.log`, `hil-run1/t6-wallet-state.txt`)
and `evidence/2026-12-27-phone-nfc/` (`acr-nucula/pay-v3-cashuA-console.log`,
`acr-nucula/acr-reads-url-console.log`, `console-01-tls-testnut.log`). Four files
(`mint-info`, `invoice`, `claim`, `stickup`) came from the session's notes under `/tmp`
(`console-main-mint{1,2,3}.log`, `console-main-stickup1.log`), which this host sweeps:
the copy here is the record. `tools/parity_extract_golden.py` is the extraction, kept
beside the data so the form above can be reproduced.

| file | the verb | what it pins |
|---|---|---|
| `help.txt` | `help` | the verb list and each help string |
| `status.txt` | `status` | field order: wifi, nfc, heap, unit, mints; per mint url, `active:` keyset, keysets, proofs |
| `balance.txt`, `balance-empty.txt` | `balance` | per proof `N sat  (keyset <id>)`, `subtotal:`, `total:`; `no proofs` |
| `wstat.txt` | `wstat` | `saves= fails= last= err= blob= proofs_loaded= load_fails=`, `nvs entries: used= free= total=` |
| `tasks.txt` | `tasks` | `name prio stack-min` table |
| `mint-list.txt`, `mint-info.txt` | `mint list`, `mint info` | `[i] <url>  (N keysets, N sat)`, `N/3 slots used`; the info shape; the `multiple mints, specify index` error |
| `invoice.txt`, `claim.txt` | `invoice 21 u=sat`, `claim <id> u=sat` | `quote:`, `amount:`, `then run: claim <quote_id>`; `minting tokens...`, `minted 21 sat` |
| `stickup.txt` | `stickup` | `[i] <url>: 21 sat in 3 proofs`, the token line, `[i] drained sat` |
| `nfc-request.txt` | `nfc request 21` | `creq: creqA…` (NUT-18), the T4T APDU trace, `swap: 3 inputs -> 3 new + 0 change`, `received 21 sat (3 proofs)`, `NFC payment received: 21 sat` |
| `nfc-url.txt` | `nfc url`, `nfc stop` | `presenting URL via NFC (N bytes, 120s)`, `nfc stopped` |
| `selftest.txt` | `selftest` | one line per vector, `self-tests PASSED` |
| `bench.txt` | `bench` | three timings in us/op (one run) |

Not captured on the bench and therefore absent: `receive <token>` (the T7 suite was
skipped), `melt`, `seed show|generate|restore|wipe`, `mint remove`, the M5Stick reader
lanes, and any V3 emission (nucula emits V4 only).

### Money rows micronuts matches on the host today

`cashu-core-lite/tests/parity_golden.rs` reads the transcripts and holds the Rust core to
them: the split of 21 (`1 + 4 + 16`, `decompose_amount`), the keyset id forms (`00` + 14
hex for the micronuts mint, `01` + 64 hex for testnut, `keyset_id_version`), the V4 decode
of nucula's self-test token (2 proofs from `https://mint.example`, amounts 2 and 8), and
the provenance of every file. `tests/parity/test_overview.py` holds the overview and the
transcripts' form. Both run in CI (below).

### Behaviour the transcripts record as defects, not contract

- An idle board is a mute Type-4 tag (Amperstrand/nucula#57 item 1). The intended
  behaviour is undecided on the nucula side; `PARITY.md` keeps it `open`.
- A V4 `cashuB` token is refused over NFC (#57 item 2); NLEN written first is parsed early
  (#57 item 3). micronuts emits V4 only, so it cannot pay a nucula board over NFC today
  (`token.nfc-v3`).
- The console echo interleaves with log lines (#57 item 4).

## How this will be CI-tested

Nothing below runs on hardware in CI today: `hil.yml` is disabled (owner decision
2026-12-04) and anything on our hardware must be manually approved and manually triggered.
The GitHub-hosted legs run on every pull request. The on-device legs name the suite that
exists or the gap, and wait for the HP labgrid (session #309 worker A) — the labgrid
coordinator being stood up on the HP host; no details here.

### Virtual legs (GitHub-hosted, every pull request)

| leg | what runs | status |
|---|---|---|
| overview | `python3 tools/parity_overview.py --check` + `python3 -m unittest discover -s tests/parity` — the overview is what its data renders; every row has a class, citations on both sides or a named absence; every `must-match` row a test or `untested`; the golden files carry provenance, no timestamps, no tokens | **exists**: the `parity-overview` job in `.github/workflows/rust-ci.yml` |
| money rows | `cargo nextest run -p cashu-core-lite --features std` — includes `tests/parity_golden.rs` (split, keyset-id form, V4 vector, provenance) | **exists**: the `host-tests` job |
| host twins | the same script against `micronuts-wallet-core` and the nucula wallet logic (the fork's host-test harness, `Amperstrand/nucula` `tests/host/`) and against CDK as the reference, on one mint and one token corpus | **gap**: nucula's harness is unported after the upstream merge (Amperstrand/nucula#59) and has no money-loop twin; `micronuts-wallet-core/tests/token_corpus.rs` is the micronuts half |
| vPICC | the matrix's virtual PICC for the Type-4 wire (cashu-nfc-matrix): a reader script and an emulated tag exchanging the APDU trace of `nfc-request.txt` | **gap**: the matrix has the ACR-as-reader cells; no vPICC replays a golden trace yet |

### On-device legs (hardware-gated, by hand or when approved)

| leg | what it proves | status |
|---|---|---|
| nucula C3 via labgrid, ACR1252 as reader | read (`nfc url`), pay V3 (`nfc request 21` → `received 21 sat`), soak (the fork's `rig/` soak with `wstat` every snapshot) | **exists as suites**: cashu-nfc-matrix `bench/nucula_acr_read.py`, `bench/nucula_acr_pay.py`, the fork's `rig/examples/soak.rs`; the labgrid places `nucula-c3` and `ref-acr1252-small` on ai-legion-small; the HP labgrid (session #309 worker A) is to carry them |
| nucula C3, console money loop | `mint add` → `invoice` → `claim` → `balance` → `stickup`, and `receive` of a micronuts V4 token, each answer compared line for line with its golden file | **gap**: cashu-nfc-matrix `suites/test_t7_nucula_wallet_cashu.py` exists but was skipped on 2026-12-26 and its assertions are keyword-tolerant; a golden-diff mode is owed |
| micronuts-esp32-wallet on its own board | `status` / `balance` / `wstat` / `receive` / `send` / `nfc` against the same mint, the same token corpus | **exists, one test**: `tests/hardware/phone/test_t5_esp32wallet_mfrc522.py` (receive via console, RTS reboot, `status` re-read); **gap**: the rest of the verbs, and a transcript form to compare with nucula's |
| phone ↔ nucula, NFC | the S20 as reader: `nfc url`, `nfc request` | **gap**: two cells wait on one physical action (the board on the phone's coil) |

The rule for every leg: a leg compares against a golden file, never against a keyword;
a golden file changes only with the firmware that produced it, and says which.
