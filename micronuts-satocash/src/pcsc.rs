//! PC/SC transport (feature `pcsc`): talk to a SatoCash card through any
//! pcscd reader — including the micronuts bench nucula CCID/vpcd readers
//! served by ccid-firmware-rs.

use crate::{CardTransport, Error};

/// SatoCash APDU size cap; the applet's status responses fit comfortably.
const MAX_RESP: usize = 512;

/// The PC/SC card as this module uses it. Production holds the real
/// `pcsc::Card`. Under `cfg(test)` the field is a boxed [`RawCard`] so the
/// host-only vector fence (`pcsc_fence.rs`) can run the real `exchange`
/// and `atr` bodies over a scripted fake — no pcscd, reader or card.
pub struct PcscTransport {
    #[cfg(not(test))]
    card: pcsc::Card,
    #[cfg(test)]
    card: Box<dyn RawCard>,
}

/// The two PC/SC calls this module makes on a connected card, named and
/// shaped exactly like `pcsc::Card`'s inherent methods so the shared
/// bodies compile against either. Test-only: production uses the inherent
/// methods; the fence's fake implements this.
#[cfg(test)]
pub(crate) trait RawCard {
    fn transmit<'buf>(
        &self,
        send_buffer: &[u8],
        receive_buffer: &'buf mut [u8],
    ) -> Result<&'buf [u8], pcsc::Error>;
    fn status2_owned(&self) -> Result<pcsc::CardStatusOwned, pcsc::Error>;
}

#[cfg(test)]
impl RawCard for pcsc::Card {
    fn transmit<'buf>(
        &self,
        send_buffer: &[u8],
        receive_buffer: &'buf mut [u8],
    ) -> Result<&'buf [u8], pcsc::Error> {
        pcsc::Card::transmit(self, send_buffer, receive_buffer)
    }
    fn status2_owned(&self) -> Result<pcsc::CardStatusOwned, pcsc::Error> {
        pcsc::Card::status2_owned(self)
    }
}

/// Reader selection: the first listed name that contains `name_substr`
/// (pcscd's order, case-sensitive), else a typed transport error.
pub(crate) fn pick_reader<'a>(
    readers: impl IntoIterator<Item = &'a std::ffi::CStr>,
    name_substr: &str,
) -> Result<String, Error> {
    readers
        .into_iter()
        .map(|r| r.to_string_lossy())
        .find(|s| s.contains(name_substr))
        .map(|s| s.into_owned())
        .ok_or(Error::Transport("no matching reader"))
}

/// R-APDU split: the last two bytes are SW, everything before is data.
/// Fewer than two bytes never happened on the wire — a typed error, never
/// a slicing panic.
pub(crate) fn split_response(r: &[u8]) -> Result<(Vec<u8>, u16), Error> {
    let n = r.len();
    if n < 2 {
        return Err(Error::Transport("short response"));
    }
    let sw = u16::from_be_bytes([r[n - 2], r[n - 1]]);
    Ok((r[..n - 2].to_vec(), sw))
}

impl PcscTransport {
    /// Connect to the first reader whose name contains `name_substr`
    /// (e.g. "Nucula", "Cherry", "ACR1252"), requiring a card present.
    pub fn connect_by_name(name_substr: &str) -> Result<Self, Error> {
        let ctx = pcsc::Context::establish(pcsc::Scope::User)
            .map_err(|_| Error::Transport("pcsc context"))?;
        let mut buf = [0; 2048];
        let readers = ctx
            .list_readers(&mut buf)
            .map_err(|_| Error::Transport("list readers"))?;
        let name = pick_reader(readers, name_substr)?;
        let cstr = std::ffi::CString::new(name).map_err(|_| Error::Transport("reader name"))?;
        let card = ctx
            .connect(&cstr, pcsc::ShareMode::Shared, pcsc::Protocols::ANY)
            .map_err(|_| Error::Transport("connect card"))?;
        #[cfg(not(test))]
        let connected = Self { card };
        #[cfg(test)]
        let connected = Self::from_raw(Box::new(card));
        Ok(connected)
    }

    /// Test-only: a transport over a scripted card (the D-98 fence).
    #[cfg(test)]
    pub(crate) fn from_raw(card: Box<dyn RawCard>) -> Self {
        Self { card }
    }

    pub fn atr(&self) -> Result<Vec<u8>, Error> {
        let st = self
            .card
            .status2_owned()
            .map_err(|_| Error::Transport("card status"))?;
        Ok(st.atr().to_vec())
    }
}

impl CardTransport for PcscTransport {
    fn exchange(
        &mut self,
        cla: u8,
        ins: u8,
        p1: u8,
        p2: u8,
        data: &[u8],
    ) -> Result<(Vec<u8>, u16), Error> {
        let cmd = crate::encode_apdu(cla, ins, p1, p2, data)?;

        let mut resp = [0; MAX_RESP];
        let r = self
            .card
            .transmit(&cmd, &mut resp)
            .map_err(|_| Error::Transport("transmit"))?;
        split_response(r)
    }
}
