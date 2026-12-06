//! Control Unit wire protocol (Digital 124/132).
//!
//! Every value is sent as ASCII characters `'0' + nibble`. Frames from the
//! Control Unit end with `$` (or `#` on errors). Over a serial cable requests
//! are wrapped as `"<payload>$`; over Bluetooth the bare payload is written and
//! notifications arrive without the leading command character.

/// Bluetooth (AppConnect) service and characteristic ids.
pub const BLE_SERVICE: &str = "39df7777-b1b4-b90b-57f1-7144ae4e4a6a";
pub const BLE_OUTPUT: &str = "39df8888-b1b4-b90b-57f1-7144ae4e4a6a";
pub const BLE_NOTIFY: &str = "39df9999-b1b4-b90b-57f1-7144ae4e4a6a";
pub const BLE_NAME: &str = "Control_Unit";

pub const SERIAL_BAUD: u32 = 19_200;

/// Poll request: the Control Unit answers with one timer event or its status.
pub const REQ_POLL: &[u8] = b"?";
/// Press the Start/Enter button.
pub const REQ_START: &[u8] = b"T22";
/// Press the Pace car / ESC button.
pub const REQ_ESC: &[u8] = b"T11";
/// Reset the Control Unit's lap timer.
pub const REQ_RESET_TIMER: &[u8] = b"=101";

/// Command words for `set_word`.
pub const WORD_SPEED: u8 = 0;
pub const WORD_BRAKE: u8 = 1;
pub const WORD_FUEL: u8 = 2;

/// "J" request: set a per-controller value (speed, brake, fuel), 0..=15.
/// Layout: `J`, byte (word | address << 5, low nibble first), value, repeat, checksum.
pub fn set_word(word: u8, address: u8, value: u8, repeat: u8) -> Vec<u8> {
    let b = (word & 0x1F) | ((address & 0x07) << 5);
    let mut v = vec![b'J', b'0' + (b & 0x0F), b'0' + (b >> 4), b'0' + (value & 0x0F), b'0' + (repeat & 0x0F)];
    let c = checksum(&v, v.len());
    v.push(b'0' + c);
    v
}

/// Ask for the Control Unit's firmware version.
pub const REQ_VERSION: &[u8] = b"0";

/// Parse a version reply (`0` + four version characters + checksum).
pub fn parse_version(buf: &[u8]) -> Option<String> {
    if buf.first() != Some(&b'0') || buf.len() < 5 {
        return None;
    }
    let v: String = buf[1..5].iter().map(|&b| b as char).collect();
    Some(v)
}

/// A decoded poll answer.
#[derive(Clone, Debug, PartialEq)]
pub enum Frame {
    /// A car (0..=7) passed a sensor. `sector` 1 is the start/finish line.
    Timer { car: usize, timestamp: u32, sector: u8 },
    Status(Status),
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Status {
    /// Fuel per car, 0..=15.
    pub fuel: [u8; 8],
    /// Start light, 0 = off, 1..=5 red lamps, higher values = countdown / false start.
    pub start: u8,
    pub mode: u8,
    /// Which cars are in the pit lane.
    pub pit: [bool; 8],
    pub display: u8,
}

pub const MODE_FUEL: u8 = 0x1;
pub const MODE_REAL: u8 = 0x2;
pub const MODE_PIT_LANE: u8 = 0x4;
pub const MODE_LAP_COUNTER: u8 = 0x8;

fn nib(b: u8) -> u8 {
    b & 0x0F
}

/// Sum of the nibbles from index 1 up to (not including) `end`.
fn checksum(buf: &[u8], end: usize) -> u8 {
    buf[1..end].iter().fold(0u32, |a, &b| a + nib(b) as u32) as u8 & 0x0F
}

fn read_u32(b: &[u8]) -> u32 {
    // Four bytes, big-endian, each byte sent low nibble first.
    let byte = |i: usize| (nib(b[i * 2]) as u32) | ((nib(b[i * 2 + 1]) as u32) << 4);
    (byte(0) << 24) | (byte(1) << 16) | (byte(2) << 8) | byte(3)
}

/// Build the bytes for a request over the serial cable.
pub fn serial_request(payload: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(payload.len() + 2);
    v.push(b'"');
    v.extend_from_slice(payload);
    v.push(b'$');
    v
}

/// Turn a Bluetooth notification into the same shape as a serial reply
/// (leading command character, no trailing `$`).
pub fn ble_to_reply(note: &[u8]) -> Vec<u8> {
    if let Some(body) = note.strip_suffix(b"$") {
        let mut v = Vec::with_capacity(note.len());
        v.push(if note.len() == 6 { b'0' } else { b'?' });
        v.extend_from_slice(body);
        v
    } else {
        note.to_vec()
    }
}

#[derive(Debug, PartialEq)]
pub enum ParseError {
    NotPoll,
    TooShort,
    Checksum,
}

/// Parse a poll reply (`?...` without the trailing `$`).
pub fn parse_poll(buf: &[u8]) -> Result<Frame, ParseError> {
    if buf.first() != Some(&b'?') {
        return Err(ParseError::NotPoll);
    }
    if buf.get(1) == Some(&b':') {
        parse_status(buf)
    } else {
        // ? addr I(8) sector chk
        if buf.len() < 12 {
            return Err(ParseError::TooShort);
        }
        if nib(buf[11]) != checksum(buf, 11) {
            return Err(ParseError::Checksum);
        }
        let addr = nib(buf[1]) as usize;
        if addr == 0 || addr > 8 {
            return Err(ParseError::NotPoll);
        }
        Ok(Frame::Timer { car: addr - 1, timestamp: read_u32(&buf[2..10]), sector: nib(buf[10]) })
    }
}

fn parse_status(buf: &[u8]) -> Result<Frame, ParseError> {
    // ? : fuel(8) start mode pit(2) display [2 extra on newer units] chk
    if buf.len() < 16 {
        return Err(ParseError::TooShort);
    }
    let chk_at = if nib(buf[15]) == checksum(buf, 15) {
        15
    } else if buf.len() >= 18 && nib(buf[17]) == checksum(buf, 17) {
        17
    } else {
        return Err(ParseError::Checksum);
    };
    let _ = chk_at;
    let mut fuel = [0u8; 8];
    for (i, f) in fuel.iter_mut().enumerate() {
        *f = nib(buf[2 + i]);
    }
    let pitmask = nib(buf[12]) | (nib(buf[13]) << 4);
    let mut pit = [false; 8];
    for (i, p) in pit.iter_mut().enumerate() {
        *p = pitmask & (1 << i) != 0;
    }
    Ok(Frame::Status(Status { fuel, start: nib(buf[10]), mode: nib(buf[11]), pit, display: nib(buf[14]) }))
}

/// Build a timer reply as the Control Unit would send it (used by tests and demo).
#[allow(dead_code)]
pub fn encode_timer(car: usize, timestamp: u32, sector: u8) -> Vec<u8> {
    let mut v = vec![b'?', b'0' + (car as u8 + 1)];
    for shift in [24u32, 16, 8, 0] {
        let byte = ((timestamp >> shift) & 0xFF) as u8;
        v.push(b'0' + (byte & 0x0F));
        v.push(b'0' + (byte >> 4));
    }
    v.push(b'0' + sector);
    let c = checksum(&v, v.len());
    v.push(b'0' + c);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timer_roundtrip() {
        let raw = encode_timer(2, 0x1234_5678, 1);
        assert_eq!(parse_poll(&raw), Ok(Frame::Timer { car: 2, timestamp: 0x1234_5678, sector: 1 }));
    }

    #[test]
    fn requests() {
        assert_eq!(serial_request(REQ_POLL), b"\"?$".to_vec());
        assert_eq!(ble_to_reply(b"1000000001X$")[0], b'?');
        // A 6-byte notification is the version reply.
        let v = ble_to_reply(b"53376$");
        assert_eq!(parse_version(&v).as_deref(), Some("5337"));
        assert_eq!(parse_version(b"?1000"), None);
    }

    #[test]
    fn set_word_encoding() {
        // speed 15 for controller 1 (address 0), sent twice
        assert_eq!(set_word(WORD_SPEED, 0, 15, 2), b"J00?21".to_vec());
        // brake 8 for controller 3 (address 2): byte = 1 | 2<<5 = 0x41 -> '1','4'
        let v = set_word(WORD_BRAKE, 2, 8, 2);
        assert_eq!(&v[..5], b"J1482");
        assert_eq!(v[5], b'0' + ((1 + 4 + 8 + 2) & 0xF));
    }

    #[test]
    fn status() {
        let mut v = b"?:".to_vec();
        v.extend_from_slice(b"FFFF0000"); // fuel (F = 0x46 -> nibble 6)
        v.extend_from_slice(b"0"); // start
        v.extend_from_slice(b"5"); // mode
        v.extend_from_slice(b"10"); // pit mask: car 1
        v.extend_from_slice(b"8"); // display
        let c = checksum(&v, v.len());
        v.push(b'0' + c);
        match parse_poll(&v) {
            Ok(Frame::Status(s)) => {
                assert!(s.pit[0] && !s.pit[1]);
                assert_eq!(s.mode, 5);
                assert_eq!(s.display, 8);
            }
            other => panic!("{other:?}"),
        }
    }
}
