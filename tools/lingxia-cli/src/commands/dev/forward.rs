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
        add_android_rule(ports, |args| run_adb(device, args))?;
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
                let _ = remove_android_rule(ports, |args| run_adb(device.as_deref(), args));
            }
            Some(PortForwardCleanup::Harmony { device, ports }) => {
                let _ = run_hdc_reverse_remove(device.as_deref(), ports);
            }
            None => {}
        }
    }
}

/// Point the device port here, whichever session held it.
fn add_android_rule(ports: Ports, adb: impl Fn(&[&str]) -> Result<String>) -> Result<()> {
    let device = format!("tcp:{}", ports.device);
    let _ = adb(&["reverse", "--remove", &device]);
    adb(&["reverse", &device, &format!("tcp:{}", ports.host)])?;
    Ok(())
}

/// Every session of one app shares its device port: a rule a newer session has since taken
/// over stays, or that session's app would reach nothing it dials next.
fn remove_android_rule(ports: Ports, adb: impl Fn(&[&str]) -> Result<String>) -> Result<()> {
    let (device, host) = (
        format!("tcp:{}", ports.device),
        format!("tcp:{}", ports.host),
    );
    let ours = adb(&["reverse", "--list"])?.lines().any(|line| {
        let mut ports = line
            .split_whitespace()
            .filter(|word| word.starts_with("tcp:"));
        ports.next() == Some(device.as_str()) && ports.next() == Some(host.as_str())
    });
    if ours {
        adb(&["reverse", "--remove", &device])?;
    }
    Ok(())
}

/// Bounded: a removal runs on the way out, where a wedged adb must not hold the session.
fn run_adb(device: Option<&str>, args: &[&str]) -> Result<String> {
    let mut command = Command::new("adb");
    if let Some(device) = device {
        command.arg("-s").arg(device);
    }
    let output = crate::platform::android::dialog_operator::output_within(
        command.args(args),
        super::operator::android::STOP_WITHIN,
    )
    .with_context(|| format!("Failed to execute adb {}", args.join(" ")))?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    ensure_command_success(output, "adb reverse")?;
    Ok(stdout)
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
    use super::{Ports, add_android_rule, remove_android_rule};
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    /// A phone's reverse table behind the `adb reverse` commands a session runs.
    #[derive(Default)]
    struct Phone(RefCell<BTreeMap<String, String>>);

    impl Phone {
        fn adb(&self, args: &[&str]) -> anyhow::Result<String> {
            let mut rules = self.0.borrow_mut();
            match args {
                ["reverse", "--list"] => {
                    return Ok(rules
                        .iter()
                        .map(|(device, host)| format!("UsbFfs {device} {host}\n"))
                        .collect());
                }
                ["reverse", "--remove", device] => {
                    rules
                        .remove(*device)
                        .ok_or_else(|| anyhow::anyhow!("listener '{device}' not found"))?;
                }
                ["reverse", device, host] => {
                    rules.insert(device.to_string(), host.to_string());
                }
                _ => anyhow::bail!("unexpected adb {args:?}"),
            }
            Ok(String::new())
        }
    }

    #[test]
    fn a_stopping_android_session_leaves_the_rule_a_newer_one_took_over() {
        let phone = Phone::default();
        let old = Ports {
            device: 39955,
            host: 50001,
        };
        let new = Ports {
            device: 39955,
            host: 50002,
        };
        add_android_rule(old, |args| phone.adb(args)).unwrap();
        add_android_rule(new, |args| phone.adb(args)).unwrap();

        remove_android_rule(old, |args| phone.adb(args)).unwrap();
        assert_eq!(
            phone.0.borrow().get("tcp:39955").map(String::as_str),
            Some("tcp:50002"),
            "the newer session's app still reaches it"
        );

        remove_android_rule(new, |args| phone.adb(args)).unwrap();
        assert!(phone.0.borrow().is_empty(), "its own rule goes with it");
    }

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
