# The line ledger

generated 2026-12-26 22:33 UTC by tools/line_ledger.py from lines.json, prs/ and GitHub (DO NOT EDIT)

The base line is `main`. New work is built on it and nowhere else.

## The lines

| branch | role | tip | last commit | open PRs | note |
|---|---|---|---|---|---|
| `main` | base | cb4c02f | 2026-12-23 | 0 | The default branch, and the only line new work is built on. |
| `tbmg-sidecar` | frozen | b8562b2 | 2026-11-13 | 0 | The walletd sidecar (micronuts-walletd, the TollGate wallet sidecar daemon) with its changes to the wallet core and cashu-core-lite: 13 commits, none on main as the same patch, no pull request, last commit 2026-11-13. Kept as a reference; what becomes of it is D1 on #196. |

## Decisions

| id | state | question | answer |
|---|---|---|---|
| D1 | open | tbmg-sidecar (the walletd sidecar: 13 commits ahead of main, 74 behind, no pull request, last commit 2026-11-13): rebase it onto main as one promotion, keep it frozen as a reference, or close it out? |  |
| D2 | open | #99, NFC reader silicon on the device lanes: MFRC522 first (#108 began that lane; #70 is its hardware gate), PN7160 first (the nucula-board lane), or both at once? |  |
| D3 | open | #101, the seed lifecycle: BIP-39 words as the form the holder sees, hex behind a flag, so a nucula wallet recovers onto micronuts hardware; or keep the raw 32-byte hex and close #101? |  |
| D4 | open | In what order are the parity items #98 to #104 built: features first (#100, #104), instrumentation first (#102), or spec work first (#103)? |  |
| D5 | open | #115, the programme umbrella, its four waves closed: keep it as the umbrella of the maintenance programme, or close it into the roadmap issue? |  |

## Open pull requests (0)

| PR | head | base | stands on | role | checks | title |
|---|---|---|---|---|---|---|

## Flags

None.
