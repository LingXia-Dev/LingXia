//! `lxdev sensors`: hold the phone in a pose, or shake it, in place of its own sensors.

use crate::client;
use crate::project::SessionInfo;
use anyhow::Result;
use clap::{Args, Subcommand};
use lingxia_control_protocol::methods::session::sensors as methods;
use serde_json::{Value, json};
use std::time::Duration;

#[derive(Args, Clone)]
pub struct SensorOptions {
    #[command(subcommand)]
    command: SensorCommand,
}

#[derive(Subcommand, Clone)]
enum SensorCommand {
    /// Turn the phone to a pose and keep it there; an angle left out is 0
    Pose {
        /// Degrees the top edge of the screen is raised; negative when lowered
        #[arg(
            long,
            value_name = "DEG",
            default_value_t = 0.,
            allow_negative_numbers = true
        )]
        pitch: f64,
        /// Degrees the right edge of the screen is lowered; negative when raised
        #[arg(
            long,
            value_name = "DEG",
            default_value_t = 0.,
            allow_negative_numbers = true
        )]
        roll: f64,
        /// Where the top edge points, in degrees clockwise from magnetic north
        #[arg(
            long,
            value_name = "DEG",
            default_value_t = 0.,
            allow_negative_numbers = true
        )]
        heading: f64,
    },
    /// Shake the phone once
    Shake,
    /// Go back to the phone's own sensors; in the Runner, lie flat again
    Reset,
}

fn request(command: &SensorCommand) -> (&'static str, Option<Value>) {
    match command {
        SensorCommand::Pose {
            pitch,
            roll,
            heading,
        } => (
            methods::POSE,
            Some(json!({ "pitchDeg": pitch, "rollDeg": roll, "headingDeg": heading })),
        ),
        SensorCommand::Shake => (methods::SHAKE, None),
        SensorCommand::Reset => (methods::RESET, None),
    }
}

/// How long the phone moves after the reply.
fn length(reply: Option<&Value>) -> Duration {
    let ms = reply.and_then(|reply| reply["durationMs"].as_u64());
    Duration::from_millis(ms.unwrap_or(0))
}

pub fn execute(info: &SessionInfo, options: SensorOptions) -> Result<()> {
    let (method, params) = request(&options.command);
    let reply = client::execute_command(&info.ws_url, method, params)?;
    std::thread::sleep(length(reply.as_ref()));
    match options.command {
        SensorCommand::Pose {
            pitch,
            roll,
            heading,
        } => println!("posed: pitch {pitch}°, roll {roll}°, heading {heading}°"),
        SensorCommand::Shake => println!("shaken"),
        SensorCommand::Reset => println!("reset"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[derive(Parser)]
    struct Cli {
        #[command(flatten)]
        options: SensorOptions,
    }

    #[test]
    fn a_pose_takes_negative_angles_and_fills_the_rest_with_zero() {
        let cli = Cli::parse_from(["sensors", "pose", "--pitch", "-30", "--heading", "90.5"]);
        let (method, params) = request(&cli.options.command);
        assert_eq!(method, "session.sensors.pose");
        assert_eq!(
            params.unwrap(),
            json!({ "pitchDeg": -30., "rollDeg": 0., "headingDeg": 90.5 })
        );
    }

    #[test]
    fn a_command_ends_with_the_movement() {
        let reply = json!({ "ok": true, "durationMs": 200 });
        assert_eq!(length(Some(&reply)), Duration::from_millis(200));
        assert_eq!(length(Some(&json!({ "ok": true }))), Duration::ZERO);
    }
}
