//! Background connection to the Control Unit (serial cable or Bluetooth).

use crate::protocol::{self, Frame};
use crate::traffic::{describe_received, describe_sent, Dir, Shared};
use std::io::Write;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub enum Transport {
    Serial(String),
    Bluetooth,
    /// Another try after a lost Bluetooth connection: looks for the track only briefly.
    BluetoothRetry,
}

/// How long Bluetooth looks for the track: when connecting by button, and on an automatic retry.
const SCAN_SECS: u64 = 15;
const RETRY_SCAN_SECS: u64 = 8;

#[derive(Clone, Copy, Debug)]
pub enum Command {
    Start,
    Esc,
    ResetTimer,
    /// Set speed, brake or fuel (word) for a controller (address 0..=7) to 0..=15.
    SetWord { word: u8, address: u8, value: u8 },
    Disconnect,
}

#[derive(Debug)]
pub enum LinkEvent {
    Connecting(String),
    Connected(String),
    Disconnected(String),
    /// A decoded message, its raw text and when it arrived on this computer.
    Frame(Frame, String, Instant),
    /// Control Unit firmware version.
    Version(String),
    Log(String),
}

pub struct Link {
    pub cmd: Sender<Command>,
    pub events: Receiver<LinkEvent>,
}

impl Link {
    pub fn open(t: Transport, traffic: Shared, repaint: impl Fn() + Send + 'static) -> Link {
        let (cmd_tx, cmd_rx) = std::sync::mpsc::channel();
        let (ev_tx, ev_rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let notify = Notifier { tx: ev_tx, repaint: Box::new(repaint), traffic };
            let result = match &t {
                Transport::Serial(port) => run_serial(port, &cmd_rx, &notify),
                Transport::Bluetooth => run_ble(&cmd_rx, &notify, SCAN_SECS),
                Transport::BluetoothRetry => run_ble(&cmd_rx, &notify, RETRY_SCAN_SECS),
            };
            let why = match result {
                Ok(()) => "Disconnected".to_string(),
                Err(e) => e,
            };
            notify.send(LinkEvent::Disconnected(why));
        });
        Link { cmd: cmd_tx, events: ev_rx }
    }
}

struct Notifier {
    tx: Sender<LinkEvent>,
    repaint: Box<dyn Fn() + Send>,
    /// Record of everything sent and received (Data page).
    traffic: Shared,
}

impl Notifier {
    fn record(&self, dir: Dir, raw: &[u8], text: String) {
        if let Ok(mut t) = self.traffic.lock() {
            t.push(dir, raw, text);
        }
    }

    /// A command went out (`raw` = the bytes as written, `payload` = without the cable's framing).
    fn sent(&self, raw: &[u8], payload: &[u8]) {
        self.record(Dir::Sent, raw, describe_sent(payload));
    }

    /// Something came in (`raw` = the bytes as received, `reply` = in the shape the app reads).
    fn received(&self, raw: &[u8], reply: &[u8], after_command: bool) {
        self.record(Dir::Received, raw, describe_received(reply, after_command));
    }

    fn info(&self, text: &str) {
        self.record(Dir::Info, b"", text.to_string());
    }

    fn send(&self, e: LinkEvent) {
        match &e {
            LinkEvent::Connecting(s) | LinkEvent::Disconnected(s) | LinkEvent::Log(s) => self.info(s),
            LinkEvent::Connected(s) => self.info(&format!("Connected: {s}")),
            _ => {}
        }
        let _ = self.tx.send(e);
        (self.repaint)();
    }
}

fn command_payload(c: Command) -> Vec<u8> {
    match c {
        Command::Start => protocol::REQ_START.to_vec(),
        Command::Esc => protocol::REQ_ESC.to_vec(),
        Command::ResetTimer => protocol::REQ_RESET_TIMER.to_vec(),
        Command::SetWord { word, address, value } => protocol::set_word(word, address, value, 2),
        Command::Disconnect => Vec::new(),
    }
}

/// Handles one reply; returns true when it was a usable poll answer.
fn handle_reply(reply: &[u8], notify: &Notifier, last_status: &mut Option<protocol::Status>) {
    let at = Instant::now();
    if let Some(v) = protocol::parse_version(reply) {
        notify.send(LinkEvent::Version(v));
        return;
    }
    let raw = String::from_utf8_lossy(reply).to_string();
    match protocol::parse_poll(reply) {
        Ok(Frame::Status(s)) => {
            if last_status.as_ref() != Some(&s) {
                *last_status = Some(s.clone());
                notify.send(LinkEvent::Frame(Frame::Status(s), raw, at));
            }
        }
        Ok(f) => notify.send(LinkEvent::Frame(f, raw, at)),
        Err(protocol::ParseError::Checksum) => {
            notify.send(LinkEvent::Log(format!("Checksum error: {}", String::from_utf8_lossy(reply))))
        }
        Err(_) => {}
    }
}

// ---------------------------------------------------------------- serial

fn run_serial(port_name: &str, cmd_rx: &Receiver<Command>, notify: &Notifier) -> Result<(), String> {
    notify.send(LinkEvent::Connecting(format!("Opening {port_name}…")));
    let mut port = serialport::new(port_name, protocol::SERIAL_BAUD)
        .timeout(Duration::from_millis(300))
        .open()
        .map_err(|e| format!("Could not open {port_name}: {e}"))?;
    notify.send(LinkEvent::Connected(format!("USB / serial on {port_name}")));
    let mut last_status = None;
    let mut misses = 0;
    // Ask for the firmware version once.
    let version = protocol::serial_request(protocol::REQ_VERSION);
    if port.write_all(&version).is_ok() {
        notify.sent(&version, protocol::REQ_VERSION);
        if let Some(reply) = read_frame(&mut *port) {
            notify.received(&reply, &reply, false);
            handle_reply(&reply, notify, &mut last_status);
        }
    }
    loop {
        match cmd_rx.try_recv() {
            Ok(Command::Disconnect) | Err(TryRecvError::Disconnected) => return Ok(()),
            Ok(c) => {
                let payload = command_payload(c);
                let bytes = protocol::serial_request(&payload);
                if port.write_all(&bytes).is_ok() {
                    notify.sent(&bytes, &payload);
                }
                if let Some(reply) = read_frame(&mut *port) {
                    notify.received(&reply, &reply, true);
                }
            }
            Err(TryRecvError::Empty) => {}
        }
        let poll = protocol::serial_request(protocol::REQ_POLL);
        port.write_all(&poll).map_err(|e| format!("Connection lost: {e}"))?;
        notify.sent(&poll, protocol::REQ_POLL);
        match read_frame(&mut *port) {
            Some(reply) => {
                notify.received(&reply, &reply, false);
                misses = 0;
                handle_reply(&reply, notify, &mut last_status);
            }
            None => {
                notify.info("No answer from the track");
                misses += 1;
                if misses == 10 {
                    notify.send(LinkEvent::Log("The track does not answer – is the Control Unit switched on?".into()));
                }
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn read_frame(port: &mut dyn serialport::SerialPort) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut b = [0u8; 1];
    let deadline = Instant::now() + Duration::from_millis(400);
    while Instant::now() < deadline {
        match port.read(&mut b) {
            Ok(1) => {
                if b[0] == b'$' || b[0] == b'#' {
                    return Some(out);
                }
                out.push(b[0]);
                if out.len() > 64 {
                    return None;
                }
            }
            _ => return None,
        }
    }
    None
}

// ---------------------------------------------------------------- bluetooth

fn run_ble(cmd_rx: &Receiver<Command>, notify: &Notifier, scan_secs: u64) -> Result<(), String> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    rt.block_on(ble_main(cmd_rx, notify, scan_secs))
}

async fn ble_main(cmd_rx: &Receiver<Command>, notify: &Notifier, scan_secs: u64) -> Result<(), String> {
    use btleplug::api::{Central, CharPropFlags, Manager as _, Peripheral as _, ScanFilter, WriteType};
    use btleplug::platform::Manager;
    use futures::StreamExt;

    let service = uuid::Uuid::parse_str(protocol::BLE_SERVICE).unwrap();
    let output = uuid::Uuid::parse_str(protocol::BLE_OUTPUT).unwrap();
    let input = uuid::Uuid::parse_str(protocol::BLE_NOTIFY).unwrap();

    notify.send(LinkEvent::Connecting("Looking for the track via Bluetooth…".into()));
    let manager = Manager::new().await.map_err(|e| format!("Bluetooth not available: {e}"))?;
    let adapter = manager
        .adapters()
        .await
        .map_err(|e| format!("Bluetooth not available: {e}"))?
        .into_iter()
        .next()
        .ok_or("No Bluetooth adapter found on this computer")?;
    adapter.start_scan(ScanFilter::default()).await.map_err(|e| format!("Scan failed: {e}"))?;

    let deadline = Instant::now() + Duration::from_secs(scan_secs);
    let unit = loop {
        if let Ok(Command::Disconnect) = cmd_rx.try_recv() {
            let _ = adapter.stop_scan().await;
            return Ok(());
        }
        let mut found = None;
        for p in adapter.peripherals().await.unwrap_or_default() {
            if let Ok(Some(props)) = p.properties().await {
                let name_ok = props.local_name.as_deref().map(|n| n.contains(protocol::BLE_NAME)).unwrap_or(false);
                if name_ok || props.services.contains(&service) {
                    found = Some(p);
                    break;
                }
            }
        }
        if let Some(p) = found {
            break p;
        }
        if Instant::now() > deadline {
            let _ = adapter.stop_scan().await;
            return Err("No track found. Switch the Control Unit on and make sure the Bluetooth adapter's light is blinking.".into());
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    };
    let _ = adapter.stop_scan().await;

    notify.send(LinkEvent::Connecting("Track found, connecting…".into()));
    unit.connect().await.map_err(|e| format!("Could not connect: {e}"))?;
    unit.discover_services().await.map_err(|e| format!("Could not read the track's services: {e}"))?;
    let chars = unit.characteristics();
    let out_ch = chars.iter().find(|c| c.uuid == output).cloned().ok_or("Track has no command channel")?;
    let in_ch = chars.iter().find(|c| c.uuid == input).cloned().ok_or("Track has no data channel")?;
    let write_type = if out_ch.properties.contains(CharPropFlags::WRITE) {
        WriteType::WithResponse
    } else {
        WriteType::WithoutResponse
    };
    unit.subscribe(&in_ch).await.map_err(|e| format!("Could not subscribe: {e}"))?;
    notify.info(&format!("Command channel {} · data channel {}", out_ch.uuid, in_ch.uuid));
    let mut stream = unit.notifications().await.map_err(|e| e.to_string())?;
    notify.send(LinkEvent::Connected("Bluetooth (AppConnect)".into()));

    let mut last_status = None;
    let mut misses = 0;
    // The first request asks for the firmware version, then we poll.
    let mut first: Option<&[u8]> = Some(protocol::REQ_VERSION);
    let lost: String = loop {
        let mut payload: Vec<u8> = first.take().unwrap_or(protocol::REQ_POLL).to_vec();
        match cmd_rx.try_recv() {
            Ok(Command::Disconnect) | Err(TryRecvError::Disconnected) => {
                let _ = unit.disconnect().await;
                return Ok(());
            }
            Ok(c) => payload = command_payload(c),
            Err(TryRecvError::Empty) => {}
        }
        // a dead connection can leave a write hanging, so give it a limit
        match tokio::time::timeout(Duration::from_secs(5), unit.write(&out_ch, &payload, write_type)).await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => break format!("Connection lost: {e}"),
            Err(_) => break "Bluetooth connection lost".into(),
        }
        notify.sent(&payload, &payload);
        let asked = payload == protocol::REQ_POLL || payload == protocol::REQ_VERSION;
        match tokio::time::timeout(Duration::from_millis(1000), stream.next()).await {
            Ok(Some(n)) if n.uuid == input => {
                misses = 0;
                notify.received(&n.value, &protocol::ble_to_reply(&n.value), !asked);
                if payload == protocol::REQ_POLL || payload == protocol::REQ_VERSION {
                    let reply = protocol::ble_to_reply(&n.value);
                    handle_reply(&reply, notify, &mut last_status);
                }
            }
            Ok(Some(n)) => notify.record(Dir::Received, &n.value, format!("Message on another channel {}", n.uuid)),
            Ok(None) => break "The track closed the connection".into(),
            Err(_) => {
                notify.info("No answer from the track within 1 s");
                misses += 1;
                if misses >= 5 {
                    let still = unit.is_connected().await.unwrap_or(false);
                    // 10 s without any answer counts as lost, even if Windows still calls it connected
                    if !still || misses >= 10 {
                        break "Bluetooth connection lost".into();
                    }
                    if misses == 5 {
                        notify.send(LinkEvent::Log("The track does not answer…".into()));
                    }
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    };
    // let go of the old connection, so that a new try can find the track again
    let _ = tokio::time::timeout(Duration::from_secs(3), unit.disconnect()).await;
    Err(lost)
}

/// Serial ports that might be a Control Unit cable.
pub fn serial_ports() -> Vec<String> {
    serialport::available_ports()
        .map(|v| v.into_iter().map(|p| p.port_name).collect())
        .unwrap_or_default()
}
