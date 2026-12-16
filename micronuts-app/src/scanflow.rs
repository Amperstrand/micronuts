//! Animated-QR scan assembly: turns raw scanner frames into app outcomes.
//!
//! The Scanning screen feeds every scanned frame through
//! [`ScanAssembler::process`]. UR fragments (`ur:<type>/<i>-<N>/<hash>/<data>`,
//! gm65-scanner format) accumulate until the sequence completes; the
//! reassembled payload must then decode as a Cashu V4 token (NUT-00). A
//! single-frame `cashu`-prefixed payload imports directly. Everything else
//! keeps the legacy ScanResult behavior.

extern crate alloc;

use alloc::string::String;

use cashu_core_lite::{decode_token, TokenV4};

use crate::qr::{decode_qr, QrPayload, UrDecoder};

/// What the Scanning screen should do after one scanned frame.
#[derive(Debug, Clone)]
pub enum ScanOutcome {
    /// A UR fragment was accepted; `received`/`total` frames are in.
    KeepScanning { received: u32, total: u32 },
    /// A complete Cashu token is ready to import (reassembled or
    /// single-frame).
    TokenReady(TokenV4),
    /// Not a token: show the payload on the ScanResult screen as before.
    ShowPayload(QrPayload),
    /// A UR fragment was rejected (e.g. hash mismatch with the sequence).
    InvalidFragment,
}

/// Accumulates UR fragments across scans. One assembler per scanning
/// session; [`ScanAssembler::reset`] on exit/restart.
pub struct ScanAssembler {
    ur: UrDecoder,
    active_hash: Option<String>,
}

impl ScanAssembler {
    pub fn new() -> Self {
        Self {
            ur: UrDecoder::new(),
            active_hash: None,
        }
    }

    pub fn reset(&mut self) {
        self.ur.reset();
        self.active_hash = None;
    }

    /// Fragment progress for the UI when no new frame has arrived.
    pub fn progress(&self) -> (u32, u32) {
        self.ur.progress()
    }

    pub fn process(&mut self, data: &[u8]) -> ScanOutcome {
        let payload = decode_qr(data);
        match payload {
            QrPayload::UrFragment { ref parsed } => {
                // Sequence binding: the first fragment's hash owns the
                // sequence; frames from another sequence are rejected.
                match &self.active_hash {
                    None => self.active_hash = Some(parsed.hash.clone()),
                    Some(h) if h == &parsed.hash => {}
                    Some(_) => return ScanOutcome::InvalidFragment,
                }
                if let Some(complete) = self.ur.feed(data) {
                    match decode_token(&complete) {
                        Ok(token) => ScanOutcome::TokenReady(token),
                        Err(_) => {
                            // Reassembled bytes are not a token — show them
                            // as text instead of wedging the scanner.
                            self.reset();
                            ScanOutcome::ShowPayload(QrPayload::PlainText(complete))
                        }
                    }
                } else if self.ur.is_active() {
                    let (received, total) = self.ur.progress();
                    ScanOutcome::KeepScanning { received, total }
                } else {
                    // The decoder refused to start a sequence (e.g. index
                    // out of range).
                    ScanOutcome::InvalidFragment
                }
            }
            QrPayload::CashuV4 { ref encoded } => match decode_token(encoded) {
                Ok(token) => ScanOutcome::TokenReady(token),
                Err(_) => ScanOutcome::ShowPayload(payload),
            },
            other => ScanOutcome::ShowPayload(other),
        }
    }
}

impl Default for ScanAssembler {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The gm65-scanner UR wire format, mirrored by the host encoder in
    // tools/hil/urtoken.py: `ur:bytes/<i>-<N>/<hash>/<raw-ascii chunk>`.
    fn fragment(i: u32, total: u32, hash: &str, chunk: &str) -> Vec<u8> {
        format!("ur:bytes/{i}-{total}/{hash}/{chunk}").into_bytes()
    }

    // cashuB + base64url(minicbor(TokenV4)) — the NUT-00 wire form produced
    // by cashu_core_lite::encode_token_wire; a minimal single-proof token.
    fn wire_token() -> String {
        use cashu_core_lite::encode_token_wire;
        let token = crate::test_util::minimal_token();
        encode_token_wire(&token).unwrap()
    }

    /// The eleven frames a Specter-DIY showed for a PSBT, as gm65-scanner #118
    /// gives them: ten of a fountain of two fragments (`1-2` to `13-2`), and
    /// the same PSBT as one code in Legacy BC-UR.
    #[rustfmt::skip]
    const SPECTER_PSBT_FRAMES: [&str; 11] = [
        "UR:CRYPTO-PSBT/1-2/LPADAOCFADBTCYVTDRJPMUHDLTHKADBKJOJKIDJYZMADAEJSAOAEAEAEADEORLYNROSRFZJOROSECWRYFXDTKKVEKKFRVLDNPTSOMUQDKTNDTASNWERKHSATGEAEAEAEAEAEZCZMZMZMAOLAMTMKAEAEAEAEAECMAEBBKNSKRDONMNTOCANSINKNFTSKEMWNGYADBWJZPSBTJKHKIDAOAEAEAEAECMAEBBRTDTJOSKFTTALPTIPALOAHTSSOSTNEZETTDKTEWTAEAEAEAEAEADADCTLAWTZSAOAEAEAEBNBBGDCP",
        "UR:CRYPTO-PSBT/2-2/LPAOAOCFADBTCYVTDRJPMUHDLTAECMAEBBTISSOTWSASWLMSRPWLNNESKBGYMYVLVECYBYLKOYCPAOAOVDPYDAEMRETYNNMSAXASPKVTJTNNGAWFJZVYSOZERKTYGLSPVTTTSFNBQZYTSRCFFLDYFYAOCXFSGRSSWDCFUENSWKJEDTNNDEVAEYPRDIMKZOTDNLWPCSSBTDBTTDWETPRTAHMSKOAOCXKSTYWSGSGSLTFTWYRHBBIARPBKKPDSWYTEFXECBADWYLMYPMUOGAVDNEUEEYOLHPADAEAEAEAEBDGDGTIM",
        "UR:CRYPTO-PSBT/4-2/LPAAAOCFADBTCYVTDRJPMUHDLTAECMAEBBTISSOTWSASWLMSRPWLNNESKBGYMYVLVECYBYLKOYCPAOAOVDPYDAEMRETYNNMSAXASPKVTJTNNGAWFJZVYSOZERKTYGLSPVTTTSFNBQZYTSRCFFLDYFYAOCXFSGRSSWDCFUENSWKJEDTNNDEVAEYPRDIMKZOTDNLWPCSSBTDBTTDWETPRTAHMSKOAOCXKSTYWSGSGSLTFTWYRHBBIARPBKKPDSWYTEFXECBADWYLMYPMUOGAVDNEUEEYOLHPADAEAEAEAEMKSOATFS",
        "UR:CRYPTO-PSBT/5-2/LPAHAOCFADBTCYVTDRJPMUHDLTAECMAEBBTISSOTWSASWLMSRPWLNNESKBGYMYVLVECYBYLKOYCPAOAOVDPYDAEMRETYNNMSAXASPKVTJTNNGAWFJZVYSOZERKTYGLSPVTTTSFNBQZYTSRCFFLDYFYAOCXFSGRSSWDCFUENSWKJEDTNNDEVAEYPRDIMKZOTDNLWPCSSBTDBTTDWETPRTAHMSKOAOCXKSTYWSGSGSLTFTWYRHBBIARPBKKPDSWYTEFXECBADWYLMYPMUOGAVDNEUEEYOLHPADAEAEAEAEGTSGCSZO",
        "UR:CRYPTO-PSBT/6-2/LPAMAOCFADBTCYVTDRJPMUHDLTHKCHBKIEOTOLTSBEAYWLVAQZWLNNESLBIDETBZHHTAGYZTCFVLCFRSOXLFHHTESFWSKIRFPKRTESGUCFAHMHFMLYHTPDYTWNTYGLSPVTTTEHHEGRAMSENLTTPDFYAOCXFSGRTDWDBTOXHKGLTOOSGDECKNHPSPCAHLSFCNSPWEBDOSKBAEOYQZRDSAAHMSKOAOENKSRTDLIHFNFWAEEMFNSSTDFMBSOEWSDTGSRYVEDRZMATMYPMUOGAVDNNURDPDSPYZOAOAEAEAEBDBEFLOL",
        "UR:CRYPTO-PSBT/8-2/LPAYAOCFADBTCYVTDRJPMUHDLTAECMAEBBTISSOTWSASWLMSRPWLNNESKBGYMYVLVECYBYLKOYCPAOAOVDPYDAEMRETYNNMSAXASPKVTJTNNGAWFJZVYSOZERKTYGLSPVTTTSFNBQZYTSRCFFLDYFYAOCXFSGRSSWDCFUENSWKJEDTNNDEVAEYPRDIMKZOTDNLWPCSSBTDBTTDWETPRTAHMSKOAOCXKSTYWSGSGSLTFTWYRHBBIARPBKKPDSWYTEFXECBADWYLMYPMUOGAVDNEUEEYOLHPADAEAEAEAEIELEMDTD",
        "UR:CRYPTO-PSBT/9-2/LPASAOCFADBTCYVTDRJPMUHDLTAECMAEBBTISSOTWSASWLMSRPWLNNESKBGYMYVLVECYBYLKOYCPAOAOVDPYDAEMRETYNNMSAXASPKVTJTNNGAWFJZVYSOZERKTYGLSPVTTTSFNBQZYTSRCFFLDYFYAOCXFSGRSSWDCFUENSWKJEDTNNDEVAEYPRDIMKZOTDNLWPCSSBTDBTTDWETPRTAHMSKOAOCXKSTYWSGSGSLTFTWYRHBBIARPBKKPDSWYTEFXECBADWYLMYPMUOGAVDNEUEEYOLHPADAEAEAEAEPALDLEBB",
        "UR:CRYPTO-PSBT/10-2/LPBKAOCFADBTCYVTDRJPMUHDLTHKCHBKIEOTOLTSBEAYWLVAQZWLNNESLBIDETBZHHTAGYZTCFVLCFRSOXLFHHTESFWSKIRFPKRTESGUCFAHMHFMLYHTPDYTWNTYGLSPVTTTEHHEGRAMSENLTTPDFYAOCXFSGRTDWDBTOXHKGLTOOSGDECKNHPSPCAHLSFCNSPWEBDOSKBAEOYQZRDSAAHMSKOAOENKSRTDLIHFNFWAEEMFNSSTDFMBSOEWSDTGSRYVEDRZMATMYPMUOGAVDNNURDPDSPYZOAOAEAEAEYLGUTLGA",
        "UR:CRYPTO-PSBT/12-2/LPBNAOCFADBTCYVTDRJPMUHDLTHKADBKJOJKIDJYZMADAEJSAOAEAEAEADEORLYNROSRFZJOROSECWRYFXDTKKVEKKFRVLDNPTSOMUQDKTNDTASNWERKHSATGEAEAEAEAEAEZCZMZMZMAOLAMTMKAEAEAEAEAECMAEBBKNSKRDONMNTOCANSINKNFTSKEMWNGYADBWJZPSBTJKHKIDAOAEAEAEAECMAEBBRTDTJOSKFTTALPTIPALOAHTSSOSTNEZETTDKTEWTAEAEAEAEAEADADCTLAWTZSAOAEAEAEDAGHUTBD",
        "UR:CRYPTO-PSBT/13-2/LPBTAOCFADBTCYVTDRJPMUHDLTAECMAEBBTISSOTWSASWLMSRPWLNNESKBGYMYVLVECYBYLKOYCPAOAOVDPYDAEMRETYNNMSAXASPKVTJTNNGAWFJZVYSOZERKTYGLSPVTTTSFNBQZYTSRCFFLDYFYAOCXFSGRSSWDCFUENSWKJEDTNNDEVAEYPRDIMKZOTDNLWPCSSBTDBTTDWETPRTAHMSKOAOCXKSTYWSGSGSLTFTWYRHBBIARPBKKPDSWYTEFXECBADWYLMYPMUOGAVDNEUEEYOLHPADAEAEAEAEGUIOYTMN",
        "UR:BYTES/TYQS5URNVF607QGQWYPQQQQQQYC59NQ5ZCJRZVRKSQ56GS3FHWZ70GTUGT3XANQ9G9Z80N24LUVNVQQQQQQQPL0LLLLSYU6EVGPQQQQQQQTQQ9ZGGWHHXT5XVJCKQS67TD3SXJAPWNL9HCUQJ6VQQQQQQQQPVQQ54VL57ZVXJ3SV0SF5KCG59G269CHCYWEFQQQQQQQQQYQ3LQ8SLGPQQQQQQQTQQ9XSCJ377Z0FJ7MWN83E0EGCLCLYRGGCEGFZQGPW02E9X76AF85HQVY64CRWNEYLXM8PE8LTH4ZWERSDRN9QKNUUXX28XPZQYGPGJVMTZA2ML0439YFCAJ928VYKMGJLREZREUR3XPMLHQH77D7HG5PZQCZ5VZ29XG8WJQNMTV7S2Z7TXFDGDC0RC6CJW9URKNZL9RF4RMXMQYQQQQQYLPTTT",
    ];

    #[test]
    fn single_frame_token_imports_directly() {
        let mut asm = ScanAssembler::new();
        let wire = wire_token().into_bytes();
        match asm.process(&wire) {
            ScanOutcome::TokenReady(t) => {
                assert_eq!(
                    t.total_amount(),
                    crate::test_util::minimal_token().total_amount()
                )
            }
            other => panic!("expected TokenReady, got {other:?}"),
        }
    }

    #[test]
    fn ur_sequence_in_order_completes() {
        let wire = wire_token();
        let (a, b) = wire.split_at(wire.len() / 2);
        let mut asm = ScanAssembler::new();
        match asm.process(&fragment(1, 2, "abcd1234", a)) {
            ScanOutcome::KeepScanning {
                received: 1,
                total: 2,
            } => {}
            other => panic!("expected KeepScanning 1/2, got {other:?}"),
        }
        match asm.process(&fragment(2, 2, "abcd1234", b)) {
            ScanOutcome::TokenReady(t) => {
                assert_eq!(
                    t.total_amount(),
                    crate::test_util::minimal_token().total_amount()
                )
            }
            other => panic!("expected TokenReady, got {other:?}"),
        }
    }

    #[test]
    fn ur_sequence_out_of_order_completes() {
        let wire = wire_token();
        let (a, b) = wire.split_at(wire.len() / 2);
        let mut asm = ScanAssembler::new();
        assert!(matches!(
            asm.process(&fragment(2, 2, "abcd1234", b)),
            ScanOutcome::KeepScanning { .. }
        ));
        assert!(matches!(
            asm.process(&fragment(1, 2, "abcd1234", a)),
            ScanOutcome::TokenReady(_)
        ));
    }

    #[test]
    fn duplicate_fragments_are_ignored_not_counted_twice() {
        let mut asm = ScanAssembler::new();
        let f = fragment(1, 3, "h", "aaaa");
        for _ in 0..2 {
            match asm.process(&f) {
                ScanOutcome::KeepScanning {
                    received: 1,
                    total: 3,
                } => {}
                other => panic!("expected KeepScanning 1/3, got {other:?}"),
            }
        }
    }

    #[test]
    fn hash_mismatch_is_invalid_and_does_not_corrupt() {
        let mut asm = ScanAssembler::new();
        asm.process(&fragment(1, 2, "aaaa", "xx"));
        assert!(matches!(
            asm.process(&fragment(2, 2, "bbbb", "yy")),
            ScanOutcome::InvalidFragment
        ));
        // The good second fragment still completes the original sequence.
        assert!(matches!(
            asm.process(&fragment(2, 2, "aaaa", "yy")),
            ScanOutcome::ShowPayload(_) // "xxyy" is not a token
        ));
    }

    #[test]
    fn reassembled_non_token_shows_as_text() {
        let mut asm = ScanAssembler::new();
        asm.process(&fragment(1, 2, "h", "hello "));
        match asm.process(&fragment(2, 2, "h", "world")) {
            ScanOutcome::ShowPayload(QrPayload::PlainText(data)) => {
                assert_eq!(data, b"hello world")
            }
            other => panic!("expected PlainText, got {other:?}"),
        }
    }

    #[test]
    fn plain_text_keeps_legacy_behavior() {
        let mut asm = ScanAssembler::new();
        match asm.process(b"just some text") {
            ScanOutcome::ShowPayload(QrPayload::PlainText(d)) => assert_eq!(d, b"just some text"),
            other => panic!("expected PlainText, got {other:?}"),
        }
    }

    #[test]
    fn bad_single_frame_token_shows_payload_not_import() {
        let mut asm = ScanAssembler::new();
        let junk = b"cashuB!!!!not-base64****";
        match asm.process(junk) {
            // decode_token falls back to raw CBOR for unprefixed data;
            // for garbage it must NOT report a ready token.
            ScanOutcome::TokenReady(_) => panic!("garbage must not import"),
            ScanOutcome::ShowPayload(_) => {}
            other => panic!("expected ShowPayload, got {other:?}"),
        }
    }

    #[test]
    fn reset_clears_partial_sequence() {
        let mut asm = ScanAssembler::new();
        asm.process(&fragment(1, 2, "h", "aa"));
        asm.reset();
        assert_eq!(asm.progress(), (0, 0));
        assert!(matches!(
            asm.process(&fragment(2, 2, "h", "bb")),
            ScanOutcome::KeepScanning {
                received: 1,
                total: 2
            }
        ));
    }

    #[test]
    fn real_token_fifteen_fragments_complete_and_decode() {
        let frags: [&str; 15] = [
            r"ur:bytes/1-15/31697202/cashuBpGFtcGRlbW86Ly9taWNyb251dHNhdWNzYXRhZHVTd2FwcGVkIHZpYSBNaWNyb2",
            r"ur:bytes/2-15/31697202/51dHNhdIGiYWlBAGFwg6RhYRBhc3hANTI1MjhkOTVmZDc0MThiNjJmNmJiNzI4OTkzMz",
            r"ur:bytes/3-15/31697202/liYmY4MTlkMWY3Y2UwZjE3MzljOTE1ZjcyMDA1MGFjYjVhZGFjWCECVLTS4rwCHKKxkL",
            r"ur:bytes/4-15/31697202/tix7DHEkRmovr2DSEq1Can9TzXwJphZKNhZVgg-EH-lQFeTp_YIk56MoV8MN1oO-bDNQ",
            r"ur:bytes/5-15/31697202/CL8Mva8Z8nz7Jhc1ggZ7ZtSNAtgJkLSBjH9xb-2T77y4NBGhS9LFMrBI9b081hclggB0",
            r"ur:bytes/6-15/31697202/t8gpDoVjBIzJ_KsVt8ojDu-ZiY0-XVgrMb8BPIttOkYWEEYXN4QGM1NmY3YmU3MDk0OT",
            r"ur:bytes/7-15/31697202/Q3MTJkMmJmMGU1NDMxZGYwYjM5NWRkY2FjZmVkOGQ2NjM5ZmExNTViN2FmYzEwMGJiY2",
            r"ur:bytes/8-15/31697202/FhY1ghAvsolyC66qbnaQlNNrZnDiF-kjxys8d4RPua9MHYRggGYWSjYWVYIKGDBBxOVv",
            r"ur:bytes/9-15/31697202/dyXRgkl_qRJOP6Z5XSls8Fu-9PgUfTL6GNYXNYIDzR5S3TIFeIc-unfQPW_uFGaAhEl1",
            r"ur:bytes/10-15/31697202/69VvPUMd7F862KYXJYIKAwOD4XvRek1n1VW2D4PHZuw2ky76LTYHoFp8rdWYtwpGFhAW",
            r"ur:bytes/11-15/31697202/FzeEA4NjA4MmY4YTE4NzZmNzA2ZGUxODI4ZWJkNTBkYTE2YjlmMjNjOGU4ZTMyYTUzOD",
            r"ur:bytes/12-15/31697202/Q3MDdmYTMzMGE4ZGVhNjE5YWNYIQNsbP10Tod0VeRI1jP3eVAJPBgUBAgEERrK4ap6Da",
            r"ur:bytes/13-15/31697202/b_jWFko2FlWCAfiTzr_W8SnHvqHDrb33IreLIJ6ZK7-QecF6OqH7VqPGFzWCBRmluzf7",
            r"ur:bytes/14-15/31697202/EdKsdYJJqMV8hHtb2B9hJEucOCoW9IT5judmFyWCD-SWhyxsl9aD8SZhPjohpMOZDba6",
            r"ur:bytes/15-15/31697202/HjUWnTgdCpDwSIeA",
        ];
        let mut asm = ScanAssembler::new();
        let mut last = None;
        for f in frags {
            last = Some(asm.process(f.as_bytes()));
        }
        match last {
            Some(ScanOutcome::TokenReady(t)) => {
                assert_eq!(t.total_amount(), 21);
                assert!(t.proof_count() >= 1);
            }
            other => panic!("expected TokenReady(21 sat), got {other:?}"),
        }
    }

    /// A PSBT as a test vector: the magic of a PSBT, then bytes that differ
    /// from one another, so that a message put together wrong does not read
    /// as right.
    fn psbt_of(len: usize) -> Vec<u8> {
        let mut psbt = alloc::vec![0u8; len];
        psbt[..5].copy_from_slice(b"psbt\xff");
        for (i, byte) in psbt.iter_mut().skip(5).enumerate() {
            *byte = (i as u8).wrapping_mul(7) ^ ((i >> 8) as u8);
        }
        psbt
    }

    /// A PSBT as the message of a fountain: a CBOR byte string with no tag,
    /// as the standard asks of a CBOR structure that is the whole of a UR
    /// (BCR-2020-005) and as a Specter-DIY sends it (its PSBT of 266 bytes is
    /// a message of 269).
    fn crypto_psbt(psbt: &[u8]) -> Vec<u8> {
        assert!(psbt.len() < 65536);
        let mut message = vec![0x59];
        message.extend_from_slice(&(psbt.len() as u16).to_be_bytes());
        message.extend_from_slice(psbt);
        message
    }

    #[test]
    fn firmware_ur_limits_decode_the_frames_of_gm65_scanner_118() {
        let (fountain, legacy) = (&SPECTER_PSBT_FRAMES[..10], SPECTER_PSBT_FRAMES[10]);

        // what the crate makes of the frames with no limits but its defaults
        let mut reference = gm65_scanner::UrDecoder::new();
        let mut psbt = None;
        for frame in fountain {
            if let Some(decoded) = reference.feed(frame.as_bytes()) {
                psbt = Some(decoded);
            }
        }
        let psbt = psbt.expect("the fountain of the issue whole under the defaults");
        reference.reset();
        let legacy_psbt = reference
            .feed(legacy.as_bytes())
            .expect("the Legacy BC-UR code of the issue read under the defaults");
        assert_eq!(psbt.len(), 266);
        assert!(psbt.starts_with(b"psbt\xff"));
        assert!(legacy_psbt.starts_with(b"psbt\xff"));

        // the assembler of the scanning screen, under the firmware's limits:
        // the progress stays within the fountain, and what comes out whole is
        // the PSBT
        let mut asm = ScanAssembler::new();
        let mut whole_at = None;
        for (read, frame) in fountain.iter().enumerate() {
            match asm.process(frame.as_bytes()) {
                ScanOutcome::KeepScanning { received, total } => {
                    assert_eq!(total, 2);
                    assert!(received <= 2);
                }
                ScanOutcome::ShowPayload(QrPayload::PlainText(data)) => {
                    assert_eq!(data, psbt, "fountain frame {} of the issue", read + 1);
                    whole_at = whole_at.or(Some(read + 1));
                }
                other => panic!("fountain frame {} of the issue: {other:?}", read + 1),
            }
        }
        assert_eq!(whole_at, Some(2), "whole from its frames 1-2 and 2-2");

        let mut asm = ScanAssembler::new();
        match asm.process(legacy.as_bytes()) {
            ScanOutcome::ShowPayload(QrPayload::PlainText(data)) => assert_eq!(data, legacy_psbt),
            other => panic!("the Legacy BC-UR code of the issue: {other:?}"),
        }
    }

    /// Feeds the frames to the assembler of a new scanning session; the number
    /// of the frame the PSBT came out whole at, checking that it is the PSBT,
    /// or `None` if none of them made it whole.
    fn reads_to_whole<F: AsRef<[u8]>>(frames: &[F], psbt: &[u8]) -> Option<usize> {
        let mut asm = ScanAssembler::new();
        for (read, frame) in frames.iter().enumerate() {
            match asm.process(frame.as_ref()) {
                ScanOutcome::KeepScanning { .. } => {}
                ScanOutcome::ShowPayload(QrPayload::PlainText(data)) => {
                    assert_eq!(data, psbt);
                    return Some(read + 1);
                }
                other => panic!("frame {}: {other:?}", read + 1),
            }
        }
        None
    }

    #[test]
    fn firmware_ur_limits_decode_a_psbt_of_8_kib_in_frames_of_about_500_bytes() {
        let limits = crate::qr::FIRMWARE_UR_LIMITS;
        let psbt = psbt_of(8 * 1024);
        let message = crypto_psbt(&psbt);
        assert!(message.len() <= limits.max_message_bytes);

        // Bytewords writes two characters for a byte: fragments of 228 bytes
        // come to frames of 512 to 515 bytes
        let mut encoder = ur::Encoder::new(&message, 228, "crypto-psbt").expect("a fountain");
        let fragments = encoder.fragment_count();
        assert_eq!(fragments, message.len().div_ceil(228));
        assert_eq!(fragments, 36);
        let frames: Vec<String> = (0..limits.max_frames)
            .map(|_| encoder.next_part().expect("a frame"))
            .collect();
        let shortest = frames.iter().map(String::len).min().unwrap();
        let longest = frames.iter().map(String::len).max().unwrap();
        assert!(
            shortest >= 480 && longest <= 560,
            "frames of {shortest} to {longest} bytes"
        );

        let shown: Vec<&str> = frames.iter().map(String::as_str).collect();
        let mut asm = ScanAssembler::new();
        assert!(matches!(
            asm.process(shown[0].as_bytes()),
            ScanOutcome::KeepScanning {
                received: 1,
                total: 36
            }
        ));

        // in the order a wallet shows them: whole with as many frames as
        // fragments; the progress stays within the fountain on the way
        assert_eq!(reads_to_whole(&shown, &psbt), Some(fragments));
        // three frames lost: a few frames more than fragments
        let kept: Vec<&str> = shown
            .iter()
            .enumerate()
            .filter(|(read, _)| ![4, 17, 30].contains(read))
            .map(|(_, frame)| *frame)
            .collect();
        assert_eq!(kept.len(), 43);
        assert_eq!(reads_to_whole(&kept, &psbt), Some(42));
        // its first two frames lost: not whole in the 44 the limits read
        assert_eq!(reads_to_whole(&shown[2..], &psbt), None);
    }

    #[test]
    fn firmware_ur_limits_refuse_what_is_beyond_them() {
        // of 456, 512 and 658 bytes: the crate's defaults read each, and the
        // firmware's limits are what refuse them
        let refused = [
            // a fountain of 41 fragments
            ur::Encoder::new(&psbt_of(8 * 1024), 200, "crypto-psbt")
                .expect("a fountain")
                .next_part()
                .expect("a frame"),
            // a message of 8197 bytes and one more
            ur::Encoder::new(&crypto_psbt(&psbt_of(8195)), 228, "crypto-psbt")
                .expect("a fountain")
                .next_part()
                .expect("a frame"),
            // a frame of 658 bytes, in parts
            format!("ur:bytes/1-1/hash/{}", "x".repeat(640)),
        ];
        for (frame, frame_bytes) in refused.iter().zip([456usize, 512, 658]) {
            assert_eq!(frame.len(), frame_bytes, "{frame:.30}");
            assert!(gm65_scanner::parse_ur_fragment(frame.as_bytes()).is_some());
            let mut asm = ScanAssembler::new();
            assert!(
                matches!(asm.process(frame.as_bytes()), ScanOutcome::InvalidFragment),
                "{frame:.30}"
            );
            assert_eq!(asm.progress(), (0, 0));
        }

        // the most they take: a fountain of 40 fragments, a sequence of 256 parts
        let mut encoder =
            ur::Encoder::new(&psbt_of(8 * 1024), 205, "crypto-psbt").expect("a fountain");
        assert_eq!(encoder.fragment_count(), 40);
        let mut asm = ScanAssembler::new();
        match asm.process(encoder.next_part().expect("a frame").as_bytes()) {
            ScanOutcome::KeepScanning {
                received: 1,
                total: 40,
            } => {}
            other => panic!("a fountain of 40 fragments: {other:?}"),
        }
        let mut asm = ScanAssembler::new();
        assert!(matches!(
            asm.process(&fragment(1, 256, "h", "aa")),
            ScanOutcome::KeepScanning {
                received: 1,
                total: 256
            }
        ));
    }

    /// The bytes of a token as a test vector: letters that differ from one
    /// byte to the next, so that a part in the wrong place shows.
    fn token_of(len: usize) -> Vec<u8> {
        (0..len)
            .map(|i| b'a' + ((i * 7 + i / 61) % 26) as u8)
            .collect()
    }

    /// A payload in the parts form of the rig (`tools/hil/urtoken.py`): in
    /// chunks of `chunk` characters, a frame each.
    fn parts_of(payload: &[u8], chunk: usize) -> Vec<Vec<u8>> {
        let total = payload.len().div_ceil(chunk).max(1);
        (0..total)
            .map(|i| {
                let part =
                    &payload[(i * chunk).min(payload.len())..((i + 1) * chunk).min(payload.len())];
                fragment(
                    i as u32 + 1,
                    total as u32,
                    "h",
                    core::str::from_utf8(part).expect("letters"),
                )
            })
            .collect()
    }

    #[test]
    fn firmware_ur_limits_read_a_token_of_at_most_8_kib_in_at_most_256_parts() {
        let limits = crate::qr::FIRMWARE_UR_LIMITS;

        // a token of 3,600 bytes in 200 parts of 18 characters
        let token = token_of(3_600);
        let frames = parts_of(&token, 18);
        assert_eq!(frames.len(), 200);
        assert_eq!(reads_to_whole(&frames, &token), Some(200));

        // the largest token: 8197 bytes, in the 121 parts of 68 characters the
        // rig makes of it; then backwards with every part read twice, the last
        // part at the 241st frame read
        let token = token_of(limits.max_message_bytes);
        let frames = parts_of(&token, 68);
        assert_eq!(frames.len(), 121);
        assert_eq!(reads_to_whole(&frames, &token), Some(121));
        let twice: Vec<Vec<u8>> = frames
            .iter()
            .rev()
            .flat_map(|frame| [frame.clone(), frame.clone()])
            .collect();
        assert_eq!(reads_to_whole(&twice, &token), Some(241));

        // one byte more: its last part would take the sequence past 8197
        // bytes, is refused, and the sequence stays at 120 of its 121 parts
        let token = token_of(limits.max_message_bytes + 1);
        let frames = parts_of(&token, 68);
        assert_eq!(reads_to_whole(&frames, &token), None);
        let mut asm = ScanAssembler::new();
        for frame in &frames {
            match asm.process(frame) {
                ScanOutcome::KeepScanning { received, total } => {
                    assert_eq!(total, 121);
                    assert!(received <= 120);
                }
                other => panic!("a token of 8198 bytes: {other:?}"),
            }
        }
        assert_eq!(asm.progress(), (120, 121));

        // 257 parts are no sequence: the crate's own count refuses them in
        // parse_ur_fragment, and the frame shows as text
        let mut asm = ScanAssembler::new();
        match asm.process(&fragment(1, 257, "h", "aa")) {
            ScanOutcome::ShowPayload(QrPayload::PlainText(data)) => {
                assert_eq!(data, fragment(1, 257, "h", "aa"));
            }
            other => panic!("a sequence of 257 parts: {other:?}"),
        }
    }
}
