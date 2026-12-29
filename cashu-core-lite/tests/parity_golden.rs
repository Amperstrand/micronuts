//! The money rows micronuts can already match on the host, held against the
//! nucula board's golden transcripts (`docs/parity-behaviour.md`,
//! `docs/PARITY.md`).
//!
//! The transcripts under `tests/parity/golden/nucula/` are the C firmware's
//! own console output — `Amperstrand/nucula` `main` `f6ebeabe`,
//! `NUCULA_BOARD_NUCULAPCB`, ESP32-C3, 2026-12-26/27 — copied from the bench
//! evidence (cashu-nfc-matrix), with ESP-IDF timestamps stripped. They are
//! read at run time, so a change on either side (the Rust core, or the
//! transcript) fails here. Run as the repo's tests are run:
//! `cargo +stable test -p cashu-core-lite --features std --test parity_golden`.

use cashu_core_lite::nuts::nut00::decompose_amount;
use cashu_core_lite::nuts::nut02::{keyset_id_version, KeysetIdVersion};
use cashu_core_lite::token::{decode_token, encode_token_wire, Proof, TokenV4, TokenV4Token};

fn golden(name: &str) -> String {
    let path = format!(
        "{}/../tests/parity/golden/nucula/{}.txt",
        env!("CARGO_MANIFEST_DIR"),
        name
    );
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The transcript without its `#` header lines.
fn body(name: &str) -> Vec<String> {
    golden(name)
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

fn from_hex(s: &str) -> Vec<u8> {
    assert!(s.len().is_multiple_of(2) && s.is_ascii());
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("hex pair"))
        .collect()
}

/// `nucula> nfc request 21` was paid; `balance` then listed the proofs.
/// nucula: `Wallet::split_amount` (main/wallet.cpp:72). Here: the same split
/// from the core, and the transcript agrees. The core's `decompose_amount`
/// yields the denominations highest first (`16, 4, 1`); the board lists them
/// lowest first — the set is the contract, the order belongs to the listing.
#[test]
fn nucula_golden_amount_split() {
    let lines = body("balance");
    let amounts: Vec<u64> = lines
        .iter()
        .filter_map(|l| {
            let t = l.trim();
            let digits: String = t.chars().take_while(char::is_ascii_digit).collect();
            if digits.is_empty() || !t[digits.len()..].starts_with(" sat") {
                return None;
            }
            digits.parse().ok()
        })
        .collect();
    assert_eq!(amounts, vec![1, 4, 16], "the board's listing of 21 sat");
    assert_eq!(
        decompose_amount(21),
        vec![16, 4, 1],
        "the core's split of 21"
    );
    let mut core = decompose_amount(21);
    core.sort_unstable();
    assert_eq!(core, amounts, "the same set of denominations");
    assert_eq!(amounts.iter().sum::<u64>(), 21);
    assert!(lines.iter().any(|l| l.contains("subtotal: 21 sat")));
    assert!(lines.iter().any(|l| l.trim() == "total: 21 sat"));
    // The empty wallet has its own line.
    let empty = body("balance-empty");
    assert_eq!(empty[0].trim(), "nucula> balance");
    assert!(empty.iter().any(|l| l.trim() == "no proofs"));
}

/// `status` shows the micronuts mint's keyset id in the v1 form
/// (`00` + 14 hex — `0022e025867793d1`) and testnut's in the v2 form
/// (`01` + 64 hex). The core's `keyset_id_version` reads both.
#[test]
fn nucula_golden_keyset_id_form() {
    let text = body("status").join("\n");
    let ids: Vec<&str> = text
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| c == ','))
        .filter(|w| {
            (w.len() == 16 || w.len() == 66)
                && w.chars()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        })
        .collect();
    let v1: Vec<&&str> = ids.iter().filter(|w| w.len() == 16).collect();
    let v2: Vec<&&str> = ids.iter().filter(|w| w.len() == 66).collect();
    assert_eq!(v1, vec![&"0022e025867793d1"], "the micronuts mint's id");
    assert_eq!(v2.len(), 3, "testnut's three keysets: msat, usd, sat");
    for w in &v1 {
        assert_eq!(keyset_id_version(w), Some(KeysetIdVersion::V0), "{w}");
    }
    for w in &v2 {
        assert_eq!(keyset_id_version(w), Some(KeysetIdVersion::V1), "{w}");
    }
    // nucula's own self-test derives the v1 and v2 forms and prints them.
    let st = body("selftest").join("\n");
    assert!(st.contains("keyset_id v1 ok (00748e67013c1a1f)"), "{st}");
    assert!(st.contains("keyset_id v2 (fee+expiry) ok (01"));
}

/// nucula's `selftest` decodes a two-proof V4 token from `https://mint.example`
/// (amounts 2 and 8; main/selftest.cpp:74-95). The C side does not publish the
/// serialized string, so the same token is rebuilt here with the same fields
/// and the Rust V4 codec is held to the decoded shape the C side asserts.
#[test]
fn nucula_golden_v4_vector() {
    let id = "0184237e63ce3423df7db2dcedc7329cff722a12b90206db53185fc31a4ca5ed96";
    let c = from_hex("02c02b73fee0e5e0ee89ac9e0b60950a0973b873bbf4f8153c451c4536173b1b0b");
    let proof = |amount: u64| Proof {
        amount,
        keyset_id: id.to_owned(),
        secret: "sec-one".to_owned(),
        c: c.clone(),
        dleq: None,
    };
    let token = TokenV4 {
        mint: "https://mint.example".to_owned(),
        unit: "sat".to_owned(),
        memo: Some("roundtrip".to_owned()),
        tokens: vec![TokenV4Token {
            keyset_id: id.to_owned(),
            proofs: vec![proof(2), proof(8)],
        }],
    };
    let wire = encode_token_wire(&token).expect("encode");
    assert!(wire.starts_with("cashuB"), "V4 wire form");
    let back = decode_token(wire.as_bytes()).expect("decode");
    assert_eq!(back, token);
    assert_eq!(
        back.tokens[0]
            .proofs
            .iter()
            .map(|p| p.amount)
            .collect::<Vec<_>>(),
        vec![2, 8]
    );
    // The board said the same, in its own words.
    let st = body("selftest").join("\n");
    assert!(
        st.contains("I cashu_cbor: decoded V4 token: 2 proofs from https://mint.example"),
        "{st}"
    );
}

/// Every golden file says what it is: the firmware, the board, the date.
#[test]
fn nucula_golden_provenance_headers() {
    let dir = format!(
        "{}/../tests/parity/golden/nucula",
        env!("CARGO_MANIFEST_DIR")
    );
    let mut n = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("txt") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# PROVENANCE\n"), "{}", path.display());
        assert!(
            text.contains("Amperstrand/nucula main f6ebeabe"),
            "{}",
            path.display()
        );
        assert!(
            text.contains("NUCULA_BOARD_NUCULAPCB"),
            "{}",
            path.display()
        );
        assert!(text.contains("#   source:"), "{}", path.display());
        // ESP-IDF timestamps are stripped; tokens are redacted.
        assert!(
            !text
                .lines()
                .any(|l| l.starts_with("I (") || l.starts_with("W (")),
            "{}",
            path.display()
        );
        assert!(
            !text.contains("cashuB") || text.contains("TOKEN REDACTED"),
            "{}",
            path.display()
        );
        n += 1;
    }
    assert!(n >= 15, "golden files: {n}");
}
