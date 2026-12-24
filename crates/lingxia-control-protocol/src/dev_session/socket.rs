use std::io::{Read, Result, Write};
use std::net::TcpStream;
use std::ops::Deref;

/// The TCP stream under a dev-session websocket whose reads time out and are tried again.
///
/// On Windows a `recv` that `SO_RCVTIMEO` ends may take bytes with it: it can fail as
/// `ERROR_IO_PENDING` (997) with data already received, and the stream is out of step from
/// there. So a read waits for data first, at most the stream's read timeout, and receives
/// only what is there.
#[derive(Debug)]
pub struct DevSocket(TcpStream);

impl DevSocket {
    pub fn new(stream: TcpStream) -> Self {
        Self(stream)
    }
}

impl Deref for DevSocket {
    type Target = TcpStream;

    fn deref(&self) -> &TcpStream {
        &self.0
    }
}

impl Read for DevSocket {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        #[cfg(windows)]
        wait_readable(&self.0)?;
        self.0.read(buf)
    }
}

impl Write for DevSocket {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        self.0.write(buf)
    }

    fn flush(&mut self) -> Result<()> {
        self.0.flush()
    }
}

/// Returns once a read would not wait: data, the end of the stream or an error is there.
#[cfg(windows)]
fn wait_readable(stream: &TcpStream) -> Result<()> {
    use std::io::{Error, ErrorKind};
    use std::os::windows::io::AsRawSocket;
    use windows::Win32::Networking::WinSock::{POLLRDNORM, SOCKET, WSAPOLLFD, WSAPoll};

    let timeout = stream.read_timeout()?.map_or(-1, |timeout| {
        i32::try_from(timeout.as_millis().max(1)).unwrap_or(i32::MAX)
    });
    let mut socket = WSAPOLLFD {
        fd: SOCKET(stream.as_raw_socket() as usize),
        events: POLLRDNORM,
        revents: Default::default(),
    };
    // SAFETY: one initialized entry, and `stream` keeps its socket open during the call.
    match unsafe { WSAPoll(&mut socket, 1, timeout) } {
        0 => Err(ErrorKind::TimedOut.into()),
        ready if ready > 0 => Ok(()),
        _ => Err(Error::last_os_error()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::ErrorKind;
    use std::net::TcpListener;
    use std::time::{Duration, Instant};

    fn pair() -> (TcpStream, DevSocket) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let peer = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        peer.set_nodelay(true).unwrap();
        (peer, DevSocket::new(listener.accept().unwrap().0))
    }

    fn timed_out(kind: ErrorKind) -> bool {
        matches!(kind, ErrorKind::TimedOut | ErrorKind::WouldBlock)
    }

    #[test]
    fn a_read_ends_at_its_timeout_and_at_the_end_of_the_stream() {
        let (peer, mut socket) = pair();
        socket
            .set_read_timeout(Some(Duration::from_millis(50)))
            .unwrap();
        let started = Instant::now();
        let error = socket.read(&mut [0; 8]).unwrap_err();
        assert!(timed_out(error.kind()));
        // The wait ended, not a `recv`, whose error would carry the system's code.
        assert_eq!(error.raw_os_error().is_none(), cfg!(windows), "{error:?}");
        assert!(started.elapsed() >= Duration::from_millis(40));
        drop(peer);
        assert_eq!(socket.read(&mut [0; 8]).unwrap(), 0);
    }

    /// Data that lands just as a read gives up still arrives, once and in order.
    #[test]
    fn timeouts_lose_no_data() {
        const MESSAGES: u32 = 400;
        let (mut peer, mut socket) = pair();
        socket
            .set_read_timeout(Some(Duration::from_millis(1)))
            .unwrap();
        let sender = std::thread::spawn(move || {
            for number in 0..MESSAGES {
                peer.write_all(&number.to_be_bytes()).unwrap();
                let pause = if number % 100 == 0 {
                    60_000
                } else {
                    500 + number % 20 * 100
                };
                std::thread::sleep(Duration::from_micros(pause.into()));
            }
        });
        let (mut received, mut timeouts) = (Vec::new(), 0);
        loop {
            let mut buf = [0; 64];
            match socket.read(&mut buf) {
                Ok(0) => break,
                Ok(read) => received.extend_from_slice(&buf[..read]),
                Err(error) if timed_out(error.kind()) => timeouts += 1,
                Err(error) => panic!("{error}"),
            }
        }
        sender.join().unwrap();
        let sent: Vec<u8> = (0..MESSAGES).flat_map(u32::to_be_bytes).collect();
        assert!(received == sent, "{} of {}", received.len(), sent.len());
        assert!(timeouts > 0, "no read timed out");
    }
}
