//! A TCP connection to a port on the phone's loopback, over the cable:
//! macOS's own `usbmuxd`.

use crate::commands::dev::operator::frame::Stream;
use anyhow::{Context, Result, anyhow, bail};
use plist::{Dictionary, Value};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

const SOCKET: &str = "/var/run/usbmuxd";
const WITHIN: Duration = Duration::from_secs(3);
const HEADER: usize = 16;
/// The plist message type of protocol version 1.
const PLIST: u32 = 8;
const REPLY_MAX: usize = 4 * 1024 * 1024;

impl Stream for UnixStream {
    fn set_read_timeout(&self, timeout: Option<Duration>) -> std::io::Result<()> {
        UnixStream::set_read_timeout(self, timeout)
    }
    fn set_write_timeout(&self, timeout: Option<Duration>) -> std::io::Result<()> {
        UnixStream::set_write_timeout(self, timeout)
    }
}

fn open() -> Result<UnixStream> {
    let stream = UnixStream::connect(SOCKET).with_context(|| format!("connecting to {SOCKET}"))?;
    stream.set_read_timeout(Some(WITHIN))?;
    stream.set_write_timeout(Some(WITHIN))?;
    Ok(stream)
}

fn exchange(stream: &mut (impl Read + Write), message: Dictionary) -> Result<Dictionary> {
    let mut body = Vec::new();
    Value::Dictionary(message).to_writer_xml(&mut body)?;
    let mut packet = Vec::with_capacity(HEADER + body.len());
    for word in [(HEADER + body.len()) as u32, 1, PLIST, 1] {
        packet.extend(word.to_le_bytes());
    }
    packet.extend(body);
    stream.write_all(&packet)?;
    let mut header = [0u8; HEADER];
    stream.read_exact(&mut header).context("usbmuxd's answer")?;
    let length = u32::from_le_bytes(header[..4].try_into().expect("4 bytes")) as usize;
    if !(HEADER..=REPLY_MAX).contains(&length) {
        bail!("usbmuxd answered {length} bytes");
    }
    let mut body = vec![0u8; length - HEADER];
    stream.read_exact(&mut body)?;
    Value::from_reader(std::io::Cursor::new(body))?
        .into_dictionary()
        .ok_or_else(|| anyhow!("usbmuxd's answer is not a dictionary"))
}

fn message(kind: &str) -> Dictionary {
    let mut message = Dictionary::new();
    message.insert("MessageType".into(), kind.into());
    message.insert("ProgName".into(), "lingxia".into());
    message.insert("ClientVersionString".into(), "lingxia".into());
    message
}

/// The id of the phone with this UDID on a cable; the same phone over Wi-Fi does not count.
fn on_usb(devices: &Dictionary, udid: &str) -> Option<u64> {
    let plain = |text: &str| text.replace('-', "").to_ascii_lowercase();
    devices
        .get("DeviceList")?
        .as_array()?
        .iter()
        .filter_map(|device| device.as_dictionary()?.get("Properties")?.as_dictionary())
        .find(|device| {
            let is = |key: &str| device.get(key).and_then(Value::as_string);
            is("ConnectionType") == Some("USB")
                && is("SerialNumber").map(plain) == Some(plain(udid))
        })?
        .get("DeviceID")?
        .as_unsigned_integer()
}

pub(super) fn attached(udid: &str) -> Result<bool> {
    let devices = exchange(&mut open()?, message("ListDevices"))?;
    Ok(on_usb(&devices, udid).is_some())
}

pub(super) fn connect(udid: &str, port: u16) -> Result<UnixStream> {
    let mut stream = open()?;
    let devices = exchange(&mut stream, message("ListDevices"))?;
    let device = on_usb(&devices, udid).ok_or_else(|| anyhow!("the iPhone is not on USB"))?;
    tunnel(&mut stream, device, port)?;
    Ok(stream)
}

/// After this the stream is the connection to the port.
fn tunnel(stream: &mut (impl Read + Write), device: u64, port: u16) -> Result<()> {
    let mut request = message("Connect");
    request.insert("DeviceID".into(), device.into());
    // The port as its network-order bytes read on this host.
    request.insert("PortNumber".into(), u64::from(port.to_be()).into());
    let answer = exchange(stream, request)?;
    match answer.get("Number").and_then(Value::as_unsigned_integer) {
        Some(0) => Ok(()),
        Some(3) => bail!("nothing listens on the iPhone's port {port}"),
        other => bail!("usbmuxd refused the connection ({other:?})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: u64, connection: &str, serial: &str) -> Value {
        let mut properties = Dictionary::new();
        properties.insert("ConnectionType".into(), connection.into());
        properties.insert("SerialNumber".into(), serial.into());
        properties.insert("DeviceID".into(), id.into());
        let mut device = Dictionary::new();
        device.insert("Properties".into(), properties.into());
        device.into()
    }

    #[test]
    fn only_the_named_phone_on_a_cable_is_picked() {
        let mut devices = Dictionary::new();
        devices.insert(
            "DeviceList".into(),
            vec![
                device(1, "Network", "0000-AB"),
                device(2, "USB", "0000-CD"),
                device(3, "USB", "0000ab"),
            ]
            .into(),
        );
        assert_eq!(on_usb(&devices, "0000-AB"), Some(3));
        assert_eq!(on_usb(&devices, "0000-EF"), None);
        devices.insert(
            "DeviceList".into(),
            vec![device(1, "Network", "0000-AB")].into(),
        );
        assert_eq!(on_usb(&devices, "0000-AB"), None);
    }

    #[test]
    fn the_port_goes_out_in_network_order() {
        let (mut ours, mut theirs) = UnixStream::pair().unwrap();
        let daemon = std::thread::spawn(move || {
            let mut header = [0u8; HEADER];
            theirs.read_exact(&mut header).unwrap();
            let length = u32::from_le_bytes(header[..4].try_into().unwrap()) as usize;
            let mut body = vec![0u8; length - HEADER];
            theirs.read_exact(&mut body).unwrap();
            let request = Value::from_reader(std::io::Cursor::new(body)).unwrap();
            let mut answer = Dictionary::new();
            answer.insert("Number".into(), 3u64.into());
            let mut body = Vec::new();
            Value::Dictionary(answer).to_writer_xml(&mut body).unwrap();
            for word in [(HEADER + body.len()) as u32, 1, PLIST, 1] {
                theirs.write_all(&word.to_le_bytes()).unwrap();
            }
            theirs.write_all(&body).unwrap();
            request.into_dictionary().unwrap()
        });
        let refused = tunnel(&mut ours, 7, 0x1234).unwrap_err();
        assert!(refused.to_string().contains("nothing listens"), "{refused}");
        let request = daemon.join().unwrap();
        let number = request.get("PortNumber").unwrap().as_unsigned_integer();
        assert_eq!(number, Some(u64::from(0x1234u16.to_be())));
    }
}
