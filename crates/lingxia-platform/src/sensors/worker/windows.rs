//! Keep WinRT objects and report intervals on a single MTA thread.
use super::*;
use windows::Devices::Sensors::{Accelerometer, Compass, Gyrometer, MagnetometerAccuracy};
use windows::Foundation::{IReference, TimeSpan};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
use windows::core::{Error, Result};

pub(super) struct Apartment;
impl Apartment {
    pub(super) fn enter() -> Result<Self> {
        unsafe {
            RoInitialize(RO_INIT_MULTITHREADED)?;
        }
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}

fn classify(error: Error) -> &'static str {
    match error.code().0 as u32 {
        0x80070005 => "E_PERMISSION_DENIED",
        _ => "E_IO",
    }
}

#[derive(Default)]
pub(super) struct Device {
    denied: [bool; 4],
    force: Option<Accelerometer>,
    rate: Option<Gyrometer>,
    compass: Option<Compass>,
    repeats: [Option<Repeat>; 4],
    pub(super) failure: Option<(Input, &'static str)>,
}

fn utc_ticks() -> i64 {
    let elapsed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    116_444_736_000_000_000 + (elapsed.as_nanos() / 100) as i64
}

/// How old a reading is, in ms. The performance count is immune to a clock change, but not every
/// driver fills it in.
fn age_ms(count: Result<IReference<TimeSpan>>, stamp: i64) -> f64 {
    let counted = || {
        let taken = count.and_then(|count| count.Value())?.Duration;
        let (mut now, mut frequency) = (0, 0);
        unsafe {
            QueryPerformanceCounter(&mut now)?;
            QueryPerformanceFrequency(&mut frequency)?;
        }
        Ok::<_, Error>(now as f64 * 1000. / frequency as f64 - taken as f64 / 10_000.)
    };
    counted()
        .ok()
        .filter(|age| (-1.0..10_000.).contains(age))
        .unwrap_or_else(|| utc_ticks().saturating_sub(stamp) as f64 / 10_000.)
}

impl Device {
    pub(super) fn probe() -> (Self, [bool; 4], bool) {
        fn probe<T>(
            sensor: Result<T>,
            min: impl FnOnce(&T) -> Result<u32>,
        ) -> (Option<T>, bool, Option<u32>) {
            let result = sensor.and_then(|s| min(&s).map(|period| (s, period)));
            match result {
                Ok((s, period)) => (Some(s), false, Some(period)),
                Err(e) => (
                    None,
                    e.code() == windows::Win32::Foundation::E_ACCESSDENIED,
                    None,
                ),
            }
        }
        let (force, df, period) = probe(
            Accelerometer::GetDefault(),
            Accelerometer::MinimumReportInterval,
        );
        let (rate, dr, _) = probe(Gyrometer::GetDefault(), Gyrometer::MinimumReportInterval);
        let (compass, dc, _) = probe(Compass::GetDefault(), Compass::MinimumReportInterval);
        let present = [
            force.is_some() || df,
            rate.is_some() || dr,
            compass.is_some() || dc,
            false,
        ];
        let device = Self {
            force,
            rate,
            compass,
            denied: [df, dr, dc, false],
            ..Default::default()
        };
        (device, present, matches!(period, Some(1..=20)))
    }
    pub(super) fn set(
        &mut self,
        input: Input,
        ms: Option<u16>,
    ) -> std::result::Result<(), &'static str> {
        self.repeats[input as usize] = None;
        macro_rules! register {
            ($field:ident,$ty:ident) => {{
                if self.denied[input as usize] {
                    self.$field = Some($ty::GetDefault().map_err(classify)?);
                    self.denied[input as usize] = false;
                }
                let s = self.$field.as_ref().ok_or("E_IO")?;
                let min = s.MinimumReportInterval().map_err(classify)?;
                let interval = ms.map_or(0, |v| u32::from(v).max(min));
                s.SetReportInterval(interval).map_err(classify)?;
            }};
        }
        match input {
            Input::Force => register!(force, Accelerometer),
            Input::Rate => register!(rate, Gyrometer),
            Input::Field => register!(compass, Compass),
            Input::Rotation | Input::North => return Err("E_IO"),
        }
        self.repeats[input as usize] = ms.map(|ms| Repeat::new(now_ms(), ms));
        Ok(())
    }
    fn read(&self, input: Input) -> Result<(i64, f64, [f64; 4], Accuracy)> {
        let unknown = Accuracy::Unknown;
        Ok(match input {
            Input::Force => {
                let r = self.force.as_ref().unwrap().GetCurrentReading()?;
                // Windows reports gravity in g. The shared layer consumes specific force.
                let g = -9.80665;
                let stamp = r.Timestamp()?.UniversalTime;
                (
                    stamp,
                    age_ms(r.PerformanceCount(), stamp),
                    [
                        r.AccelerationX()? * g,
                        r.AccelerationY()? * g,
                        r.AccelerationZ()? * g,
                        0.,
                    ],
                    unknown,
                )
            }
            Input::Rate => {
                let r = self.rate.as_ref().unwrap().GetCurrentReading()?;
                let stamp = r.Timestamp()?.UniversalTime;
                (
                    stamp,
                    age_ms(r.PerformanceCount(), stamp),
                    [
                        r.AngularVelocityX()?.to_radians(),
                        r.AngularVelocityY()?.to_radians(),
                        r.AngularVelocityZ()?.to_radians(),
                        0.,
                    ],
                    unknown,
                )
            }
            Input::Field => {
                let r = self.compass.as_ref().unwrap().GetCurrentReading()?;
                let quality = match r.HeadingAccuracy().ok() {
                    Some(MagnetometerAccuracy::High) => Accuracy::High,
                    Some(MagnetometerAccuracy::Approximate) => Accuracy::Medium,
                    Some(MagnetometerAccuracy::Unreliable) => Accuracy::Unreliable,
                    _ => unknown,
                };
                let stamp = r.Timestamp()?.UniversalTime;
                (
                    stamp,
                    age_ms(r.PerformanceCount(), stamp),
                    [r.HeadingMagneticNorth()?.rem_euclid(360.), 0., 0., 0.],
                    quality,
                )
            }
            Input::Rotation | Input::North => unreachable!(),
        })
    }
    pub(super) fn pump(&mut self, mut emit: impl FnMut(Event)) {
        for input in INPUTS {
            let i = input as usize;
            if self.repeats[i].is_none() {
                continue;
            }
            match self.read(input) {
                Ok((stamp, age, data, accuracy)) => {
                    let repeat = self.repeats[i].as_mut().unwrap();
                    if let Some(time) = repeat.time(stamp, age, now_ms()) {
                        emit(Event {
                            input,
                            time,
                            data,
                            accuracy,
                        });
                    }
                }
                // A nullable WinRT reading marshals as Error::empty() before the first report.
                Err(e) if e.code().0 == 0 => continue,
                Err(e) => {
                    self.failure = Some((input, classify(e)));
                    break;
                }
            }
        }
    }
}

pub(super) fn permitted(_: Kind) -> bool {
    true
}
pub(super) fn display_turns() -> Option<u8> {
    use windows::Win32::Graphics::Gdi::{DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW};
    let mut mode = DEVMODEW {
        dmSize: std::mem::size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    unsafe {
        EnumDisplaySettingsW(
            windows::core::PCWSTR::null(),
            ENUM_CURRENT_SETTINGS,
            &mut mode,
        )
        .as_bool()
        .then_some(mode.Anonymous1.Anonymous2.dmDisplayOrientation.0 as u8)
    }
}
