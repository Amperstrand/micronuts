extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use cashu_core_lite::TokenV4;
use core::fmt;

use gm65_scanner::{parse_ur_fragment, ParsedUrFragment, PayloadType, UrLimits};

#[derive(Debug, Clone)]
pub enum QrPayload {
    CashuV4 { encoded: Vec<u8> },
    CashuV3 { json: Vec<u8> },
    UrFragment { parsed: ParsedUrFragment },
    PlainText(Vec<u8>),
    Binary(Vec<u8>),
}

#[derive(Debug, Clone)]
pub enum DecodedPayload {
    CashuToken(TokenV4),
    CashuV4Raw { encoded: Vec<u8>, error: String },
    UrFragment { index: u32, total: u32 },
    UrComplete(TokenV4),
    PlainText(Vec<u8>),
    Binary(Vec<u8>),
}

impl QrPayload {
    pub fn is_cashu(&self) -> bool {
        matches!(self, QrPayload::CashuV4 { .. } | QrPayload::CashuV3 { .. })
    }

    pub fn is_ur(&self) -> bool {
        matches!(self, QrPayload::UrFragment { .. })
    }

    pub fn raw_data(&self) -> &[u8] {
        match self {
            QrPayload::CashuV4 { encoded } => encoded,
            QrPayload::CashuV3 { json } => json,
            QrPayload::UrFragment { parsed } => &parsed.data,
            QrPayload::PlainText(data) => data,
            QrPayload::Binary(data) => data,
        }
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            QrPayload::CashuV4 { .. } => "Cashu V4 Token",
            QrPayload::CashuV3 { .. } => "Cashu V3 Token",
            QrPayload::UrFragment { .. } => "UR Fragment",
            QrPayload::PlainText(_) => "Plain Text",
            QrPayload::Binary(_) => "Binary Data",
        }
    }

    pub fn decode(&self) -> DecodedPayload {
        match self {
            QrPayload::CashuV4 { encoded } => match cashu_core_lite::decode_token(encoded) {
                Ok(token) => DecodedPayload::CashuToken(token),
                Err(e) => DecodedPayload::CashuV4Raw {
                    encoded: encoded.clone(),
                    error: alloc::format!("{:?}", e),
                },
            },
            QrPayload::CashuV3 { json } => DecodedPayload::PlainText(json.clone()),
            QrPayload::UrFragment { parsed } => DecodedPayload::UrFragment {
                index: parsed.index,
                total: parsed.total,
            },
            QrPayload::PlainText(data) => DecodedPayload::PlainText(data.clone()),
            QrPayload::Binary(data) => DecodedPayload::Binary(data.clone()),
        }
    }
}

impl fmt::Display for QrPayload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            QrPayload::CashuV4 { encoded } => {
                write!(f, "CashuV4({} bytes)", encoded.len())
            }
            QrPayload::CashuV3 { json } => {
                write!(f, "CashuV3({} bytes)", json.len())
            }
            QrPayload::UrFragment { parsed } => {
                write!(f, "UR Fragment {}/{}", parsed.index, parsed.total)
            }
            QrPayload::PlainText(data) => {
                write!(f, "PlainText({} bytes)", data.len())
            }
            QrPayload::Binary(data) => {
                write!(f, "Binary({} bytes)", data.len())
            }
        }
    }
}

impl fmt::Display for DecodedPayload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DecodedPayload::CashuToken(token) => {
                write!(
                    f,
                    "CashuToken(mint={}, amount={})",
                    token.mint,
                    token.total_amount()
                )
            }
            DecodedPayload::CashuV4Raw { encoded, error } => {
                write!(f, "CashuV4Raw({} bytes, error={})", encoded.len(), error)
            }
            DecodedPayload::UrFragment { index, total } => {
                write!(f, "UrFragment({}/{})", index, total)
            }
            DecodedPayload::UrComplete(token) => {
                write!(
                    f,
                    "UrComplete(mint={}, amount={})",
                    token.mint,
                    token.total_amount()
                )
            }
            DecodedPayload::PlainText(data) => {
                write!(f, "PlainText({} bytes)", data.len())
            }
            DecodedPayload::Binary(data) => {
                write!(f, "Binary({} bytes)", data.len())
            }
        }
    }
}

pub fn decode_qr(data: &[u8]) -> QrPayload {
    let data = strip_scanner_artifacts(data);

    if let Some(fragment) = parse_ur_fragment(data) {
        return QrPayload::UrFragment { parsed: fragment };
    }

    let payload_type = gm65_scanner::classify_payload(data);
    match payload_type {
        PayloadType::CashuV4 => QrPayload::CashuV4 {
            encoded: data.to_vec(),
        },
        PayloadType::CashuV3 => QrPayload::CashuV3 {
            json: data.to_vec(),
        },
        PayloadType::Url | PayloadType::PlainText => QrPayload::PlainText(data.to_vec()),
        PayloadType::Binary => QrPayload::Binary(data.to_vec()),
        PayloadType::UrFragment => QrPayload::PlainText(data.to_vec()),
    }
}

fn strip_scanner_artifacts(data: &[u8]) -> &[u8] {
    let mut end = data.len();
    while end > 0 && matches!(data[end - 1], 0x00 | 0x0A | 0x0D | b' ') {
        end -= 1;
    }
    &data[..end]
}

pub fn is_qr_payload(data: &[u8]) -> bool {
    data.starts_with(b"cashuB")
        || data.starts_with(b"cashuA")
        || data.starts_with(b"ur:")
        || core::str::from_utf8(data).is_ok()
}

use gm65_scanner::UrDecoder as Gm65UrDecoder;

/// The limits every UR decoder of the firmware is built with: this crate's
/// ([`UrDecoder::new`], for the scanning screen and the scanner commands over
/// USB) and the one of the `firmware` crate. Sized for the firmware's heap,
/// 128 KiB of SDRAM shared with everything else (`HEAP_SIZE` in
/// `firmware/src/main.rs`), on 2026-12-15. The host wallet keeps the defaults
/// of the crate (`micronuts-wallet/src/gm65.rs`).
///
/// A QR code is not trusted. The fountain of a multi-part UR keeps something
/// of every frame it reads until the decoder is reset, and the defaults of the
/// crate let a stream that never completes hold about 5 MiB of a 128 KiB
/// heap. The most these five numbers let a hostile stream hold, by the
/// formulas in the doc of `UrLimits` (gm65-scanner `a2eac01`, a 32-bit
/// target). One decoder holds one sequence at a time, so the most is the most
/// of one form:
///
/// ```text
///   fountain:  max_frames     x (8 x max_fragments + max_frame_bytes / 2 + 96)
///            + max_fragments  x (max_frame_bytes / 2 + 48)
///            + 2 x max_message_bytes
///            = 46 x (8 x 40 + 640 / 2 + 96)  + 40 x (640 / 2 + 48)  + 2 x 8197
///            = 46 x 736 + 40 x 368 + 16394   = 64970 bytes (63.4 KiB)
///   parts:     max_message_bytes + max_parts x 20
///            = 8197 + 256 x 20               = 13317 bytes (13.0 KiB)
///   one part:  3 x min(max_message_bytes, max_frame_bytes / 2)
///            = 3 x 320                       =   960 bytes
/// ```
///
/// each half the heap at most ([`WORST_CASE_UR_BYTES`]: a const assertion
/// fails the build for each form a change to the numbers takes past that).
///
/// What the numbers take, and refuse:
///
/// - A frame of at most 640 bytes: the frames a Specter-DIY shows for a PSBT
///   are 323 to 446 bytes (gm65-scanner #118), and Bytewords writes two
///   characters for a byte, so fragments of 228 bytes come to frames of 512
///   to 515 bytes. A longer frame is refused before anything is kept of it.
/// - A message of at most 8197 bytes, and as much data in the parts of a
///   token, joined: a PSBT of 8 KiB as a CBOR byte string, and some bytes
///   over. Longer: refused.
/// - A fountain of at most 40 fragments. A PSBT of 8 KiB in frames of about
///   500 bytes is 36 fragments (8197 / 228, rounded up); a wallet that cuts
///   it smaller makes more, and the 41st is refused.
/// - A fountain made whole within 46 frames read, a frame read again counted
///   while it is on the screen. A fountain of 36 is whole at its 36th frame
///   when none is lost, and took 42 with three lost (5, 18 and 31); with its
///   first two lost it was not whole in the 44 left. A fountain not whole by
///   then stays not whole until the scan is restarted.
/// - A sequence in parts (`ur:<type>/<index>-<total>/<hash>/<data>`, the form
///   of the Cashu tokens this wallet receives) of at most 256 parts, the
///   crate's default, and of at most 8197 bytes: a token of at most 8 KiB,
///   in the 121 parts of 68 characters that `tools/hil/urtoken.py` makes of
///   it. A part that would take the sequence past 8197 bytes is refused and
///   the sequence left as it was, so a token one byte longer is never whole.
pub const FIRMWARE_UR_LIMITS: UrLimits = UrLimits {
    max_frame_bytes: 640,
    max_fragments: 40,
    max_parts: 256,
    max_message_bytes: 8 * 1024 + 5,
    max_frames: 46,
};

/// Half the firmware's heap: the most [`FIRMWARE_UR_LIMITS`] may let a
/// hostile stream hold.
const WORST_CASE_UR_BYTES: usize = 64 * 1024;

/// The most a fountain that never completes can make a decoder hold under
/// `limits`: the formula in the doc of `UrLimits`.
const fn worst_case_fountain_bytes(limits: &UrLimits) -> usize {
    limits.max_frames * (8 * limits.max_fragments + limits.max_frame_bytes / 2 + 96)
        + limits.max_fragments * (limits.max_frame_bytes / 2 + 48)
        + 2 * limits.max_message_bytes
}

/// The most a sequence in parts can make a decoder hold under `limits`: the
/// formula in the doc of `UrLimits`.
const fn worst_case_parts_bytes(limits: &UrLimits) -> usize {
    limits.max_message_bytes + limits.max_parts * 20
}

/// The most a part in one frame can make a decoder hold under `limits`: the
/// formula in the doc of `UrLimits`.
const fn worst_case_one_part_bytes(limits: &UrLimits) -> usize {
    3 * if limits.max_message_bytes < limits.max_frame_bytes / 2 {
        limits.max_message_bytes
    } else {
        limits.max_frame_bytes / 2
    }
}

const _: () = assert!(worst_case_fountain_bytes(&FIRMWARE_UR_LIMITS) <= WORST_CASE_UR_BYTES);
const _: () = assert!(worst_case_parts_bytes(&FIRMWARE_UR_LIMITS) <= WORST_CASE_UR_BYTES);
const _: () = assert!(worst_case_one_part_bytes(&FIRMWARE_UR_LIMITS) <= WORST_CASE_UR_BYTES);

pub struct UrDecoder(Gm65UrDecoder);

impl UrDecoder {
    /// A decoder holding a frame to [`FIRMWARE_UR_LIMITS`].
    pub fn new() -> Self {
        Self(Gm65UrDecoder::with_limits(FIRMWARE_UR_LIMITS))
    }

    pub fn reset(&mut self) {
        self.0.reset();
    }

    pub fn feed(&mut self, data: &[u8]) -> Option<Vec<u8>> {
        self.0.feed(data)
    }

    pub fn progress(&self) -> (u32, u32) {
        self.0.progress()
    }

    pub fn is_active(&self) -> bool {
        self.0.is_active()
    }

    pub fn is_complete(&self) -> bool {
        self.0.is_complete()
    }
}

impl Default for UrDecoder {
    fn default() -> Self {
        Self::new()
    }
}

pub use gm65_scanner::ScannerModel;
pub use gm65_scanner::ScannerState;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn firmware_ur_limits_hold_half_the_heap_at_most() {
        let (limits, defaults) = (FIRMWARE_UR_LIMITS, UrLimits::DEFAULT);
        assert_eq!(worst_case_fountain_bytes(&limits), 64_970);
        assert_eq!(worst_case_parts_bytes(&limits), 13_317);
        assert_eq!(worst_case_one_part_bytes(&limits), 960);
        assert_eq!(worst_case_fountain_bytes(&defaults), 5_353_482);
        assert_eq!(worst_case_parts_bytes(&defaults), 267_269);
        assert_eq!(worst_case_one_part_bytes(&defaults), 6_144);
    }
}
