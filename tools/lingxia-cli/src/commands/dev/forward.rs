use super::*;

pub(super) struct DevPortForward {
    cleanup: Option<PortForwardCleanup>,
}

/// Device port and host port of one reverse rule.
#[derive(Clone, Copy)]
pub(super) struct Ports {
    pub(super) device: u16,
    pub(super) host: u16,
}

enum PortForwardCleanup {
    Android {
        device: Option<String>,
        ports: Ports,
    },
    Harmony {
        device: Option<String>,
        ports: Ports,
    },
}

impl DevPortForward {
    /// The app dials `ports.device` on the phone; the rule carries it to `ports.host` here.
    pub(super) fn android(device: Option<&str>, ports: Ports) -> Result<Self> {
        let _ = run_adb_reverse_remove(device, ports.device);
        run_adb_reverse(device, ports)?;
        println!(
            "  {} adb reverse tcp:{} -> tcp:{}",
            "✓".green(),
            ports.device,
            ports.host
        );
        Ok(Self {
            cleanup: Some(PortForwardCleanup::Android {
                device: device.map(ToOwned::to_owned),
                ports,
            }),
        })
    }

    pub(super) fn harmony(device: Option<&str>, ports: Ports) -> Result<Self> {
        let _ = run_hdc_reverse_remove(device, ports);
        run_hdc_reverse(device, ports)?;
        println!(
            "  {} hdc rport tcp:{} -> tcp:{}",
            "✓".green(),
            ports.device,
            ports.host
        );
        Ok(Self {
            cleanup: Some(PortForwardCleanup::Harmony {
                device: device.map(ToOwned::to_owned),
                ports,
            }),
        })
    }
}

impl Drop for DevPortForward {
    fn drop(&mut self) {
        match self.cleanup.take() {
            Some(PortForwardCleanup::Android { device, ports }) => {
                let _ = run_adb_reverse_remove(device.as_deref(), ports.device);
            }
            Some(PortForwardCleanup::Harmony { device, ports }) => {
                let _ = run_hdc_reverse_remove(device.as_deref(), ports);
            }
            None => {}
        }
    }
}

fn adb_command(device: Option<&str>) -> Command {
    let mut command = Command::new("adb");
    if let Some(device) = device {
        command.arg("-s").arg(device);
    }
    command
}

fn run_adb_reverse(device: Option<&str>, ports: Ports) -> Result<()> {
    let output = adb_command(device)
        .args([
            "reverse",
            &format!("tcp:{}", ports.device),
            &format!("tcp:{}", ports.host),
        ])
        .output()
        .context("Failed to execute adb reverse")?;
    ensure_command_success(output, "adb reverse")
}

/// Bounded: it runs on the way out, where a wedged adb must not hold the session.
fn run_adb_reverse_remove(device: Option<&str>, port: u16) -> Result<()> {
    let output = crate::platform::android::dialog_operator::output_within(
        adb_command(device).args(["reverse", "--remove", &format!("tcp:{port}")]),
        super::operator::android::STOP_WITHIN,
    )
    .context("Failed to execute adb reverse --remove")?;
    ensure_command_success(output, "adb reverse --remove")
}

fn hdc_command(device: Option<&str>) -> Command {
    let mut command = Command::new("hdc");
    if let Some(device) = device {
        command.arg("-t").arg(device);
    }
    command
}

fn run_hdc_reverse(device: Option<&str>, ports: Ports) -> Result<()> {
    let (device_port, host_port) = (
        format!("tcp:{}", ports.device),
        format!("tcp:{}", ports.host),
    );
    // A dev session that died uncleanly leaves its reverse rule behind, and
    // the device-side listener it holds makes the re-added rule report OK
    // while `uv_listen` fails on-device. Clear every rule on this device port,
    // whatever host port an earlier session got.
    let listed = hdc_command(device).args(["fport", "ls"]).output();
    let listed = listed.map(|out| String::from_utf8_lossy(&out.stdout).into_owned());
    for (rule_device, rule_host) in reverse_rules_on(&listed.unwrap_or_default(), &device_port) {
        let _ = hdc_command(device)
            .args(["fport", "rm", &rule_device, &rule_host])
            .output();
    }
    let output = hdc_command(device)
        .args(["rport", &device_port, &host_port])
        .output()
        .context("Failed to execute hdc rport")?;
    ensure_command_success(output, "hdc rport")
}

/// The reverse rules in `hdc fport ls` output whose device side is `device_port`.
fn reverse_rules_on(listing: &str, device_port: &str) -> Vec<(String, String)> {
    listing
        .lines()
        .filter(|line| line.contains("[Reverse]"))
        .filter_map(|line| {
            let mut ports = line
                .split_whitespace()
                .filter(|word| word.starts_with("tcp:"));
            let (device, host) = (ports.next()?, ports.next()?);
            (device == device_port).then(|| (device.to_owned(), host.to_owned()))
        })
        .collect()
}

fn run_hdc_reverse_remove(device: Option<&str>, ports: Ports) -> Result<()> {
    let output = hdc_command(device)
        .args([
            "fport",
            "rm",
            &format!("tcp:{} tcp:{}", ports.device, ports.host),
        ])
        .output()
        .context("Failed to execute hdc fport rm")?;
    ensure_command_success(output, "hdc fport rm")
}

#[cfg(test)]
mod tests {
    #[test]
    fn stale_reverse_rules_on_a_device_port_are_found_whatever_their_host_port() {
        let listing = "4ABV    tcp:39189 tcp:39453    [Reverse]\n\
                       4ABV    tcp:39453 tcp:39453    [Reverse]\n\
                       4ABV    tcp:39189 tcp:5000    [Forward]\n";
        assert_eq!(
            super::reverse_rules_on(listing, "tcp:39189"),
            vec![("tcp:39189".to_owned(), "tcp:39453".to_owned())]
        );
    }
}
