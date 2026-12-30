//! The D-98 executing fence, the micronuts-satocash side
//! (ccid-firmware-rs#171; D-98 on Amperstrand/amperstrand-ops#291,
//! option b: keep both transports, fence them, no source crossing).
//!
//! `pcsc-vectors.json`, beside the crate, is one synthetic corpus of PC/SC
//! protocol facts — reader selection, the APDU case forms, the R-APDU
//! split, the status map, the transport-error map — committed
//! byte-identical here and in ccid-firmware-rs
//! (`crates/ccid-pcsc-host/tests/pcsc-vectors.json`). The corpus is data
//! and the only thing the two repositories share: each drives its own
//! implementation through the same cases, so a divergence fails the fence
//! on the side that moved. The cross-repo pin is the file's sha256; a
//! change in one repository must be mirrored, byte for byte, into the
//! other.
//!
//! Two halves. The APDU builder and the client's status mapping need no
//! PC/SC and run on every build. Reader selection, the split, the
//! transport's verbatim status and the transport-error map live in
//! `src/pcsc.rs` and run with `--features pcsc` — over a scripted fake
//! card behind `RawCard`, so the real `exchange` and `atr` bodies run end
//! to end and the `pcsc` crate is never asked for a context.
//! `connect_by_name`'s own three PC/SC steps (context, list readers,
//! connect) need pcscd and are not driven: the corpus marks their messages
//! `host_only: false`, and the fence fails if a `host_only: true` step has
//! no driver here.
//!
//! What this fence does not cover, by design: the SatoCash applet
//! semantics (INS codes, payloads, the wallet) stay this crate's own and
//! are pinned by its existing tests and the bench-vector replay.

use crate::{encode_apdu, CardTransport, Error, SatocashClient};
use serde_json::Value;
use sha2::{Digest, Sha256};

const CORPUS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/pcsc-vectors.json");
const CORPUS_DIGEST_FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/pcsc-vectors.sha256");
/// sha256 of `pcsc-vectors.json` — the cross-repo pin. The twin fence in
/// ccid-firmware-rs carries the same constant beside the same bytes.
const CORPUS_DIGEST: &str = "b4c2fb79e1a50fad26ddb85d4f7ce0c5b27fa43f67653ba80d66b2a2c6752985";
const SCHEMA: &str = "amperstrand.pcsc-vectors/1";
const THIS_COPY: &str = "micronuts-satocash/pcsc-vectors.json";

// ---- corpus access ---------------------------------------------------------

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn from_hex(s: &str) -> Vec<u8> {
    assert!(s.len().is_multiple_of(2), "odd hex length in corpus: {s:?}");
    s.as_bytes()
        .chunks(2)
        .map(|pair| {
            let pair = std::str::from_utf8(pair).expect("hex is ASCII");
            u8::from_str_radix(pair, 16).expect("hex digits in corpus")
        })
        .collect()
}

fn byte_of(row: &Value, key: &str) -> u8 {
    u8::from_str_radix(
        row[key].as_str().unwrap_or_else(|| panic!("missing {key}")),
        16,
    )
    .unwrap_or_else(|e| panic!("{key} is not a hex byte: {e}"))
}

fn sw_of(row: &Value, key: &str) -> u16 {
    let b = from_hex(row[key].as_str().unwrap_or_else(|| panic!("missing {key}")));
    assert_eq!(b.len(), 2, "{key} must be the two status bytes");
    u16::from_be_bytes([b[0], b[1]])
}

fn data_of(row: &Value) -> Vec<u8> {
    match row.get("data_repeat") {
        Some(rep) => {
            let byte = from_hex(rep["byte"].as_str().expect("data_repeat.byte"))[0];
            vec![byte; rep["count"].as_u64().expect("data_repeat.count") as usize]
        }
        None => from_hex(row["data_hex"].as_str().expect("data_hex")),
    }
}

fn digest_of(bytes: &[u8]) -> String {
    hex(Sha256::digest(bytes).as_slice())
}

/// The corpus, refusing unpinned bytes: no case ever runs against a file
/// that is not the one both repositories agreed on.
fn load() -> Value {
    let bytes = std::fs::read(CORPUS).expect("pcsc-vectors.json committed beside the crate");
    assert_eq!(
        digest_of(&bytes),
        CORPUS_DIGEST,
        "pcsc-vectors.json is not the pinned corpus; mirror the twin (ccid-firmware-rs crates/ccid-pcsc-host/tests/pcsc-vectors.json) and both constants"
    );
    serde_json::from_slice(&bytes).expect("valid JSON")
}

/// `(id, row)` for every row of a corpus section.
fn rows(section: &str) -> Vec<(String, Value)> {
    load()[section]["cases"]
        .as_array()
        .unwrap_or_else(|| panic!("corpus section {section} has no cases"))
        .iter()
        .map(|row| (row["id"].as_str().unwrap_or("?").to_string(), row.clone()))
        .collect()
}

fn build(row: &Value) -> Result<Vec<u8>, Error> {
    let data = data_of(row);
    encode_apdu(
        byte_of(row, "cla"),
        byte_of(row, "ins"),
        byte_of(row, "p1"),
        byte_of(row, "p2"),
        &data,
    )
}

// ---- the pin ---------------------------------------------------------------

#[test]
fn corpus_is_the_pinned_file() {
    let bytes = std::fs::read(CORPUS).expect("committed beside the crate");
    assert_eq!(
        digest_of(&bytes),
        CORPUS_DIGEST,
        "pcsc-vectors.json changed: mirror the same bytes into ccid-firmware-rs and both constants"
    );
    let sidecar = std::fs::read_to_string(CORPUS_DIGEST_FILE).expect("committed beside the corpus");
    assert_eq!(
        sidecar.split_whitespace().next(),
        Some(CORPUS_DIGEST),
        "pcsc-vectors.sha256 drifted"
    );
    let v: Value = serde_json::from_slice(&bytes).expect("valid JSON");
    assert_eq!(v["schema"], SCHEMA);
    assert_eq!(v["version"], 1);
    assert!(
        v["provenance"]["twins"]
            .as_array()
            .expect("provenance.twins")
            .iter()
            .any(|t| t.as_str().unwrap_or("").contains(THIS_COPY)),
        "the corpus must name this repository's copy ({THIS_COPY})"
    );
}

// ---- APDU builder (every build) --------------------------------------------

#[test]
fn apdu_cases_build_byte_exact() {
    let mut built = 0;
    for (id, row) in rows("apdu_build") {
        let Some(want) = row["expect_hex"].as_str() else {
            continue;
        };
        let got = build(&row).unwrap_or_else(|e| panic!("{id}: {e}"));
        assert_eq!(hex(&got), want, "{id}");
        built += 1;
    }
    assert!(built > 0);
}

#[test]
fn apdu_cases_refuse_more_than_255_bytes_as_a_typed_error() {
    let mut refused = 0;
    for (id, row) in rows("apdu_build") {
        let Some(kind) = row["expect_error"].as_str() else {
            continue;
        };
        let len = row["refused_len"].as_u64().expect("refused_len") as usize;
        assert_eq!(kind, "data_too_long", "{id}: unknown refusal kind");
        assert_eq!(data_of(&row).len(), len, "{id}");
        assert_eq!(
            build(&row),
            Err(Error::Malformed("apdu data exceeds short-Lc field (255)")),
            "{id}: refused, never wrapped"
        );
        refused += 1;
    }
    assert!(refused > 0);
}

/// The 6700 Le rule's consequence, executed: every invariant the corpus
/// names is checked on every built case. An invariant without a check here
/// fails the fence rather than being ignored.
#[test]
fn apdu_invariants_hold_on_every_built_case() {
    let names: Vec<String> = load()["apdu_build"]["invariants"]
        .as_array()
        .expect("invariants")
        .iter()
        .map(|v| v.as_str().expect("invariant name").to_string())
        .collect();
    assert!(!names.is_empty());
    for (id, row) in rows("apdu_build") {
        if row["expect_hex"].is_null() {
            continue;
        }
        let cmd = build(&row).unwrap();
        let n = data_of(&row).len();
        for name in &names {
            let holds = match name.as_str() {
                "case2_is_5_bytes_with_le_00" => n != 0 || (cmd.len() == 5 && cmd[4] == 0),
                "case3_is_5_plus_lc_with_lc_equal_to_data_len" => {
                    n == 0 || (cmd.len() == 5 + n && cmd[4] as usize == n)
                }
                "never_case1" => cmd.len() != 4,
                "never_six_byte_zero_data_form" => !(n == 0 && cmd.len() == 6 && cmd[4] == 0),
                "never_trailing_le" => n == 0 || cmd.len() == 5 + n,
                "never_extended" => n == 0 || (cmd[4] != 0 && cmd.len() < 7 + n),
                other => panic!("corpus invariant `{other}` has no check in this fence"),
            };
            assert!(holds, "{id}: {name} does not hold on {}", hex(&cmd));
        }
    }
}

// ---- the client's status mapping (every build) -----------------------------

/// Answers `(data, sw)` verbatim, like a card would; records the command
/// bytes `encode_apdu` produced so the wire can be checked too.
struct Verbatim {
    answers: Vec<(Vec<u8>, u16)>,
    sent: Vec<Vec<u8>>,
}

impl CardTransport for Verbatim {
    fn exchange(
        &mut self,
        cla: u8,
        ins: u8,
        p1: u8,
        p2: u8,
        data: &[u8],
    ) -> Result<(Vec<u8>, u16), Error> {
        let cmd = encode_apdu(cla, ins, p1, p2, data)?;
        self.sent.push(cmd);
        Ok(self.answers.remove(0))
    }
}

/// `select()` is the client method that maps the SW before it parses
/// anything: a non-OK SW must come back as `Error::Sw(sw)` carrying the
/// exact word, and the wire bytes must be the SELECT the corpus pins
/// (`apdu_build/case3_select_aid`).
#[test]
fn client_maps_the_status_word_before_parsing() {
    let select_wire = rows("apdu_build")
        .into_iter()
        .find(|(id, _)| id == "case3_select_aid")
        .map(|(_, row)| row["expect_hex"].as_str().expect("expect_hex").to_string())
        .expect("corpus pins the SELECT APDU");
    let mut ok = 0;
    let mut not_ok = 0;
    for (id, row) in rows("status_map") {
        let data = from_hex(row["data_hex"].as_str().expect("data_hex"));
        let sw = sw_of(&row, "sw");
        let mut client = SatocashClient::new(Verbatim {
            answers: vec![(data.clone(), sw)],
            sent: Vec::new(),
        });
        let got = client.select();
        if row["ok"] == Value::Bool(true) {
            assert_eq!(sw, 0x9000, "{id}: only 9000 is OK");
            assert!(
                got.is_ok(),
                "{id}: 9000 must complete the caller's success path: {got:?}"
            );
            ok += 1;
        } else {
            assert_ne!(sw, 0x9000, "{id}");
            assert_eq!(got, Err(Error::Sw(sw)), "{id}");
            not_ok += 1;
        }
        assert_eq!(
            hex(&client.transport().sent[0]),
            select_wire,
            "{id}: the SELECT on the wire"
        );
    }
    assert!(ok > 0 && not_ok > 0);
}

// ---- the PC/SC half (feature `pcsc`) ---------------------------------------

#[cfg(feature = "pcsc")]
mod pcsc_half {
    use super::*;
    use crate::pcsc::{pick_reader, PcscTransport, RawCard};
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::ffi::CStr;
    use std::rc::Rc;

    pub(super) enum Answer {
        /// Bytes the card puts on the wire (data || SW).
        Wire(Vec<u8>),
        /// A PC/SC failure at the `Card::transmit` / `Card::status` call.
        Failure(pcsc::Error),
    }

    struct Script {
        answers: VecDeque<Answer>,
        heard: Vec<Vec<u8>>,
    }

    /// A card with a script: one answer per transmit, in order; every
    /// command it hears is recorded. Cloned handles share the script so the
    /// test can read `heard` back while the card sits inside a transport.
    #[derive(Clone)]
    pub(super) struct FakeCard(Rc<RefCell<Script>>);

    impl FakeCard {
        pub(super) fn new(answers: Vec<Answer>) -> Self {
            Self(Rc::new(RefCell::new(Script {
                answers: answers.into(),
                heard: Vec::new(),
            })))
        }

        pub(super) fn heard(&self) -> Vec<Vec<u8>> {
            self.0.borrow().heard.clone()
        }

        fn next(&self) -> Answer {
            self.0
                .borrow_mut()
                .answers
                .pop_front()
                .expect("fake card: no scripted answer left")
        }
    }

    impl RawCard for FakeCard {
        fn transmit<'buf>(
            &self,
            send: &[u8],
            recv: &'buf mut [u8],
        ) -> Result<&'buf [u8], pcsc::Error> {
            self.0.borrow_mut().heard.push(send.to_vec());
            match self.next() {
                Answer::Failure(e) => Err(e),
                Answer::Wire(bytes) => {
                    if bytes.len() > recv.len() {
                        // what pcsclite answers when the response does not fit
                        return Err(pcsc::Error::InsufficientBuffer);
                    }
                    recv[..bytes.len()].copy_from_slice(&bytes);
                    Ok(&recv[..bytes.len()])
                }
            }
        }

        fn status2_owned(&self) -> Result<pcsc::CardStatusOwned, pcsc::Error> {
            match self.next() {
                Answer::Failure(e) => Err(e),
                Answer::Wire(_) => panic!("fake card: atr() is not driven by the corpus"),
            }
        }
    }

    pub(super) fn transport_over(fake: &FakeCard) -> PcscTransport {
        PcscTransport::from_raw(Box::new(fake.clone()))
    }

    fn pcsc_error_named(name: &str) -> pcsc::Error {
        match name {
            "CommError" => pcsc::Error::CommError,
            "Timeout" => pcsc::Error::Timeout,
            "ReaderUnavailable" => pcsc::Error::ReaderUnavailable,
            other => panic!("corpus names a pcsc error this fence cannot build: {other}"),
        }
    }

    fn reader_names(row: &Value) -> Vec<std::ffi::CString> {
        row["readers"]
            .as_array()
            .expect("readers")
            .iter()
            .map(|r| {
                std::ffi::CString::new(r.as_str().expect("reader name")).expect("no interior NUL")
            })
            .collect()
    }

    fn substring_of(row: &Value) -> &str {
        row["substring"].as_str().expect("substring")
    }

    #[test]
    fn reader_selection_first_containing_name_wins() {
        let mut ran = 0;
        for (id, row) in rows("reader_selection") {
            let Some(want) = row["expect_reader"].as_str() else {
                continue;
            };
            let names = reader_names(&row);
            let got = pick_reader(names.iter().map(|n| n.as_c_str()), substring_of(&row));
            assert_eq!(got.as_deref(), Ok(want), "{id}");
            ran += 1;
        }
        assert!(ran > 0);
    }

    #[test]
    fn reader_selection_no_containing_name_is_a_typed_transport_error() {
        let mut ran = 0;
        for (id, row) in rows("reader_selection") {
            let Some(kind) = row["expect_error"].as_str() else {
                continue;
            };
            let names = reader_names(&row);
            let got = pick_reader(names.iter().map(|n| n.as_c_str()), substring_of(&row));
            match (kind, got) {
                ("no_matching_reader", Err(Error::Transport(m))) => {
                    assert_eq!(m, "no matching reader", "{id}")
                }
                (_, other) => panic!("{id}: expected {kind}, got {other:?}"),
            }
            ran += 1;
        }
        assert!(ran > 0);
    }

    /// The split, driven through the real `CardTransport::exchange` over
    /// the scripted card: the transport builds the APDU, the card answers,
    /// the real body splits.
    #[test]
    fn response_split_through_the_real_transport() {
        let mut split = 0;
        let mut short = 0;
        for (id, row) in rows("response_split") {
            let raw = from_hex(row["raw_hex"].as_str().expect("raw_hex"));
            let fake = FakeCard::new(vec![Answer::Wire(raw)]);
            let mut t = transport_over(&fake);
            let got = t.exchange(0x00, 0xC0, 0x00, 0x00, &[]);
            if let Some(kind) = row["expect_error"].as_str() {
                assert_eq!(kind, "short_response", "{id}");
                assert_eq!(got, Err(Error::Transport("short response")), "{id}");
                short += 1;
            } else {
                let want = (
                    from_hex(row["expect_data_hex"].as_str().expect("expect_data_hex")),
                    sw_of(&row, "expect_sw"),
                );
                assert_eq!(got, Ok(want), "{id}");
                split += 1;
            }
            assert_eq!(
                fake.heard(),
                vec![vec![0x00, 0xC0, 0x00, 0x00, 0x00]],
                "{id}: one transmit, the case-2 form"
            );
        }
        assert!(split > 0 && short > 0);
    }

    #[test]
    fn status_map_transport_returns_data_and_sw_verbatim() {
        let cmd = load()["status_map"]["command"].clone();
        let wire = from_hex(cmd["wire_hex"].as_str().expect("wire_hex"));
        let data = data_of(&cmd);
        let mut ran = 0;
        for (id, row) in rows("status_map") {
            let mut raw = from_hex(row["data_hex"].as_str().expect("data_hex"));
            raw.extend_from_slice(&sw_of(&row, "sw").to_be_bytes());
            let fake = FakeCard::new(vec![Answer::Wire(raw)]);
            let mut t = transport_over(&fake);
            let got = t.exchange(
                byte_of(&cmd, "cla"),
                byte_of(&cmd, "ins"),
                byte_of(&cmd, "p1"),
                byte_of(&cmd, "p2"),
                &data,
            );
            assert_eq!(
                got,
                Ok((
                    from_hex(row["data_hex"].as_str().unwrap()),
                    sw_of(&row, "sw")
                )),
                "{id}: the transport does not judge the SW"
            );
            assert_eq!(
                fake.heard(),
                vec![wire.clone()],
                "{id}: the corpus command on the wire"
            );
            ran += 1;
        }
        assert!(ran > 0);
    }

    /// The whole comparable stack minus pcscd: client → real
    /// `PcscTransport::exchange` → `encode_apdu` → scripted card → real
    /// split → the client's SW mapping.
    #[test]
    fn status_map_through_the_real_transport_and_client() {
        let select_wire = rows("apdu_build")
            .into_iter()
            .find(|(id, _)| id == "case3_select_aid")
            .map(|(_, row)| row["expect_hex"].as_str().expect("expect_hex").to_string())
            .expect("corpus pins the SELECT APDU");
        let mut ran = 0;
        for (id, row) in rows("status_map") {
            let sw = sw_of(&row, "sw");
            let mut raw = from_hex(row["data_hex"].as_str().expect("data_hex"));
            raw.extend_from_slice(&sw.to_be_bytes());
            let fake = FakeCard::new(vec![Answer::Wire(raw)]);
            let mut client = SatocashClient::new(transport_over(&fake));
            let got = client.select();
            if row["ok"] == Value::Bool(true) {
                assert!(got.is_ok(), "{id}: {got:?}");
            } else {
                assert_eq!(got, Err(Error::Sw(sw)), "{id}");
            }
            assert_eq!(hex(&fake.heard()[0]), select_wire, "{id}");
            ran += 1;
        }
        assert!(ran > 0);
    }

    #[test]
    fn transport_error_steps_host_only_become_typed_errors_never_panic() {
        let steps: Vec<(String, Value)> = load()["transport_errors"]["steps"]
            .as_array()
            .expect("steps")
            .iter()
            .map(|s| (s["id"].as_str().unwrap_or("?").to_string(), s.clone()))
            .collect();
        let host_only: Vec<&(String, Value)> = steps
            .iter()
            .filter(|(_, s)| s["host_only"] == Value::Bool(true))
            .collect();
        assert!(
            !host_only.is_empty(),
            "corpus carries no host-only transport-error steps"
        );
        let mut driven = 0;
        for (id, step) in &host_only {
            let message = step["message"].as_str().unwrap_or("?");
            let err = match id.as_str() {
                "no_matching_reader" => {
                    pick_reader(std::iter::empty::<&CStr>(), "nothing listed").unwrap_err()
                }
                "card_status" => {
                    let e = pcsc_error_named(step["pcsc_error"].as_str().expect("pcsc_error"));
                    transport_over(&FakeCard::new(vec![Answer::Failure(e)]))
                        .atr()
                        .unwrap_err()
                }
                id if id.starts_with("transmit_") => {
                    // the card's transmit fails: the caller gets a typed
                    // error — a panic here fails this test
                    let e = pcsc_error_named(step["pcsc_error"].as_str().expect("pcsc_error"));
                    let mut t = transport_over(&FakeCard::new(vec![Answer::Failure(e)]));
                    t.exchange(0x00, 0xA4, 0x04, 0x00, &[]).unwrap_err()
                }
                id if id.starts_with("short_response_") => {
                    let raw = from_hex(step["raw_hex"].as_str().expect("raw_hex"));
                    assert!(raw.len() < 2, "{id}: not a short response");
                    let mut t = transport_over(&FakeCard::new(vec![Answer::Wire(raw)]));
                    t.exchange(0x00, 0xA4, 0x04, 0x00, &[]).unwrap_err()
                }
                other => {
                    panic!("corpus step `{other}` is host_only but this fence has no driver for it")
                }
            };
            match &err {
                Error::Transport(m) => assert_eq!(*m, message, "{id}"),
                other => panic!("{id}: expected a transport error, got {other:?}"),
            }
            assert!(err.to_string().ends_with(message), "{id}: {err}");
            driven += 1;
        }
        assert_eq!(driven, host_only.len());
    }
}
