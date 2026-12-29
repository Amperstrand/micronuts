# micronuts — agent onboarding

Cashu on microcontrollers: `cashu-core-lite` (no_std core) + hardware wallet
firmware + a backend-driven demo/prototype mint. Rust workspace; own git repo
(vendored inside cashu-cf at `src/micronuts/` — keep it a separate repo).

## The board

This project runs on the STM32F469I-DISCO, and **the board's facts live once, in the
BSP** — `Amperstrand/embassy-stm32f469i-disco`, at the tag `v0.3.0` (`2ff1f2a`): its
pins, the panels and their timing, the known issues, the clock pitfalls, the Renode
platform, the HIL contract, the camera bench, the evidence ledger. The map of where
each fact is: [the handbook's board page](https://github.com/Amperstrand/hackathon-tooling/blob/main/docs/handbook/board-stm32f469i-disco.md). What this project uses: the `firmware` crate: `DisplayCtrl::try_new`, `sdram_init!`, `reset_usb_phy`, `send_with_zlp`.
A fact learned about the board is filed on the BSP first and linked from here. Where
this file still states board lore, it is this project's own experience of it — the
canonical text is the BSP's.

## CI does not run automatically (owner decision, 2026-12-04)

There are **no self-hosted runners** (`bench`, `legion-vm` were removed) and `hil.yml`
is disabled. `fuzz-nightly` keeps running on GitHub's runners and skips its
self-hosted lane by itself. Tests that need the bench are run **by hand**, from a
bench session.
Do not restart, re-register, repair or re-enable a runner or that workflow — not to
fix a red run, not to get a nightly green. Any CI that ever runs on our hardware again
must be **manually approved AND manually triggered**. GitHub-hosted workflows are
unchanged.

## Layout

| Crate | Role |
|---|---|
| `cashu-core-lite/` | no_std + alloc Cashu core (NUT-00..09/12/13), spec-quote-pinned |
| `micronuts-mint/` | The mint (backend-driven prototype; `LightningBackend` seam) |
| `micronuts-audit-adapter/` | axum JSON↔CBOR-RPC bridge; 13 NUT endpoints |
| `walletport/` | Offline gate validator + fuzz harness |
| `micronuts-app/` + `firmware/` | STM32F469I wallet hardware |
| `host-mint-tool/` | USB-CDC demo signer |
| `micronuts-fips-bridge/` | microfips service-boundary adapter |
| `micronuts-wallet/` | Host Cashu wallet (Slint UI + REST `MintClient` + engine on `PersistentWallet`); `--demo` runs the full mint/send/receive/melt cycle |
| `micronuts-esp32-mint/` | ESP32 esp-idf std mint front-end (standalone, house-style) |

## Commands (the sanctioned battery — mirrors `.github/workflows/rust-ci.yml`)

```bash
cargo +stable test -p cashu-core-lite --features std -p walletport -p micronuts-mint -p micronuts-fips-bridge
cargo +stable test -p micronuts-wallet
cargo +stable test -p micronuts-mint --features backend-upstream
cargo clippy -p cashu-core-lite -p walletport -p host-mint-tool -p micronuts-mint -p micronuts-fips-bridge -p micronuts-audit-adapter -p micronuts-wallet --all-targets -- -D warnings
cargo build -p cashu-core-lite -p walletport --target thumbv7em-none-eabihf
(cd firmware && cargo build --release)
cargo fmt --all --check
```

Do NOT `cargo test --workspace` on host — embassy-executor platform-feature
unification breaks it; the per-package split above is the workaround.

Spec-quote drift: `greatspectate check` per `cashu-core-lite/specquotes.toml`
(verbatim NUT quotes in `// NUT #XX:` comments; nuts clone at
`cashu-core-lite/nuts/`). Note zsh needs explicit file globs, not `$FILES`.

## Runtime knobs (mint_server / audit-adapter)

- `MICRONUTS_UPSTREAM_MINT` — upstream Cashu mint settlement backend
  (rugs02 model); unset = auto-settling FakeWallet.
- `MICRONUTS_RESERVE_BOOTSTRAP_SATS` — reserve bootstrap margin (default 1000).
- `MICRONUTS_UPSTREAM_PAY_TIMEOUT_SECS` — settle-poll window for real
  upstreams that need an external payer (default 5s; signut runs use 240).
- `MICRONUTS_MINT_STATE_FILE` / `MICRONUTS_RESERVE_STATE_FILE` — durable
  state (atomic snapshots; corrupt files REFUSE to boot; cross-era reserve
  snapshots panic). See docs/PERSISTENCE-DESIGN.md.
- `MICRONUTS_MINT_KEYSET_SEED` — 64-hex (32-byte) entropic keyset seed for
  `mint_server` (#56: the demo keyset derives from a PUBLIC seed — never
  custody value with it; a state file without this seed prints a loud
  warning). Device firmware never uses it: the esp32-mint generates and
  NVS-persists its own seed on first boot (CI source-guards that the
  device crate references no demo-keyset constructor).
- Wallet e2e harness (`scripts/e2e_wallet.mjs`): `PAY_CMD` (payer snippet,
  run with `$INVOICE`), `SETTLE_POLL_TRIES`/`SETTLE_POLL_MS`, `MELT_INVOICE`
  + `MELT_AMOUNT`. Signut recipe: pay both the user quote and the printed
  bootstrap invoice via ssh → cln-hub nsenter lightning-cli.
- Rust wallet (`micronuts-wallet --demo`): `MICRONUTS_WALLET_MINT` — mint
  base URL for the demo cycle (default `http://127.0.0.1:3030`; needs
  `micronuts-audit-adapter` running, which needs `MICRONUTS_MINT_BIN`
  when the global cargo target dir hides `target/debug/mint_server`).


## QR rig (tools/hil, 2026-09-11)

Cross-project bench rig (CYD QR source → GM65 → F469 wallet CDC), gm65-scanner
harness lineage: BenchLock FIRST, then the labgrid place `micronuts-qr-rig`
(tokens from the microfips bench exporter — acquiring it excludes gm65
sessions). `make hil-place`, `make test-qr-scanin`. The F469 is shared with
gm65-scanner: sessions backup the 2 MiB image and restore it in `finally`.
Bench/labgrid canon (coordinator address, queueing via `reserve --wait`,
exclusion domains, exporter state) lives in **conwrt-bench
`docs/labgrid-coordination.md`** — the cross-project single source of
truth.
Hard-won protocol facts live in docs/QR-RIG-SESSION-PLAN-2026-09-11.md
(60 s splash before CDC; quiet cadence after trigger; silent continuous
mode 0x92; ACK-leak strip; module degradation → xHCI power-cycle).

## Modularity rule (owner directive 2026-09-11 — see bolty-rs B28 for the full lesson)

Shared logic lives in exactly one crate and projects inherit it: QR-scanner
logic is gm65-scanner's (`ScanPolicy::start_scanning`, sanitize-in-read,
`deep_sleep_reboot` heal — consume, never reimplement); board glue (screen
settings for the F469 / CYD / Lilygo S3 class) belongs in the BSP crates;
when this repo discovers itself hand-rolling module or board lore, that is
a bug in the upstream crate — file it, promote the API, delete the local
copy. Superseded code is removed, not fenced (`micronuts-esp32-bridge`
was the first removal of this audit).

## Rules

1. **Never file PRs/issues on upstream projects without human review** —
   document findings here first (cashu-core-lite/AGENTS.md policy).
2. Upstream `cashu` crate stays a dev/test oracle and (host/esp-idf only)
   runtime crypto provider; the embedded core stays no_std.
3. The `MintService`/CBOR-RPC boundary stays pure `cashu-core-lite` types
   (see micronuts-mint/PARITY.md invariant).
4. Money: any funded testing against external mints follows the cashu-cf
   AGENTS.md taxonomy — testnut/fake = free rein, signet = free rein,
   mainnet = never without explicit owner approval.
5. ESP32 builds run from `micronuts-esp32-mint/` with the `esp` toolchain;
   verify the artifact with `file` (host-binary trap).
6. **Wallet-interop tooling targets cashu-ts v4+ ONLY** (owner directive
   2026-09-02). cashu-ts 3.x is legacy — do not write new tests, scripts, or
   assertions against v3 idioms (`requestMint`, plain-number amounts). The
   e2e harness (`scripts/e2e_wallet.mjs`) hard-fails on majors < 4. Same
   rule noted in cashu-cf (ISSUE-098) and hackathon-tooling.

## Key docs

- `docs/ROADMAP.md` — phase order + ownership for open work
- `docs/PARITY.md` — the parity overview with nucula, the C firmware (generated from
  `docs/parity.json` by `tools/parity_overview.py`; behaviour half and golden
  transcripts: `docs/parity-behaviour.md`)
- `docs/AUDIT-2026-09-02-mint-prototype.md` — full audit + gap list
- `micronuts-mint/PARITY.md` — upstream parity map
- `docs/PERSISTENCE-DESIGN.md` — durable state (phases 1-3)
- `docs/STATUS-AND-TEST-PLAN.md` — hardware verification plan
- `docs/MINT-WALLET-DEMO.md` — RPC/wallet demo architecture

## Bench session protocol (B29, 2026-09-13 — full lesson: bolty-rs lessons-learned B29)

Shared-bench hardware (CYD, GM65, F469) is a commons. Every session that
acquires the rig:

1. **Check-in probe** (before any test work): `python3 tools/hil/bringup.py
   --skip-flash` F1+F2 — CYD answers ID, GM65 reports connected=1.
   Record the result; a degraded bench is named in session notes, never
   silently absorbed.
2. **Classify wedges before healing**: GM65 ACKs + no decodes = class 1
   (idle/deep-sleep); init VERIFY fails = class 2 (factory-heal 0x14);
   init fails after factory-heal = class 3 (physical board power-cycle
   — unplug both USB + ST-Link 10 s; no software fix proven).
3. **Check-out**: re-run the probe; leave the bench in a known state.

The GM65 wedge recovery matrix lives in gm65-scanner's AGENTS.md —
that crate owns all module lore (modularity rule).

## Process hygiene — teardown + orphan collection (2026-09-17 sweep)

Found by the 2026-09-17 sweep: `micronuts-audit-adapter` and `mint_server`
(debug builds from `~/.cargo-target`) running since Sep 12 on
ai-legion-small with no owning session alive.

### Spawn → teardown

| Artifact | Teardown |
|---|---|
| micronuts-audit-adapter | `pkill -f micronuts-audit-adapter` |
| mint_server (nucula backend) | `pkill -f "cargo-target/debug/mint_server"` |

### Orphan hunt (run before ending a session)

```bash
pgrep -af "micronuts\|mint_server" | grep -v grep
```

### Rules

1. Long-running device/mint helpers on shared boxes run under
   `systemd-run --user --unit=micronuts-<name>` so the next session finds
   them by unit name instead of pgrep archaeology.
2. The session and its helpers die together: teardown belongs on the
   session exit checklist, after the last assertion.

## CYD (ESP32-3248S035) hardware rules

**Never `erase_flash` this board without first dumping the NVS partition**
(`esptool read-flash 0x9000 0x20000` — the FULL 128 KiB NVS per the current
micronuts-esp32-wallet/partitions.csv; the old `0x10000` length copies only
half and predates the NVS enlargement). This chip **cannot regenerate RF
calibration data after an NVS wipe** — the factory `cal_data`/`cal_mac`/
`cal_version` blobs in the `nvs.net80211` namespace are mandatory. A full
erase destroys them; every subsequent build fails at `esp_wifi_start` with
`ESP_FAIL` regardless of code, partition layout, or credentials.

Recovery: restore the known-good NVS region from a pre-erase backup.
Gold copies live in `conwrt-bench/data/bench/cyd-esp-fail-20260929/`
(nvs-knowngood-20260927.bin, nvs-recovered-20260930.bin). App-only flash
at `0x30000` (the current factory offset) is safe; `0x10000`/`0x20000`
are OLD-2MB-bench-layout addresses (HANDOFF-2026-09-19) and now land
INSIDE the 128 KiB NVS — flashing there wipes wallet + RF-cal state.

Known hardware quirks: touch controller absent on this unit; ch8 (upper
2.4GHz) association fails (calibration artifact — ch1 portals join fine).
