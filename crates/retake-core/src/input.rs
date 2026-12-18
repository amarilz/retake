//! Input negotiation and bounded transfer from the real-time thread.
use cpal::{
    SampleFormat as Format, SupportedStreamConfig, SupportedStreamConfigRange,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use ringbuf::{
    HeapCons, HeapProd, HeapRb,
    traits::{Consumer, Observer, Producer, Split},
};
use serde::Serialize;
use std::sync::{
    Arc,
    atomic::{AtomicU8, AtomicU64, Ordering},
};

#[derive(Serialize)]
pub struct Input {
    pub formats: Vec<InputFormat>,
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

pub fn inputs() -> Result<Vec<Input>, String> {
    let host = cpal::default_host();
    let default = host.default_input_device().and_then(|d| d.id().ok());
    let devices = host.input_devices().map_err(|e| e.to_string())?;
    Ok(devices
        .filter_map(|device| {
            let id = device.id().ok()?;
            Some(Input {
                formats: device
                    .supported_input_configs()
                    .map(formats)
                    .unwrap_or_default(),
                is_default: Some(&id) == default.as_ref(),
                id: id.to_string(),
                name: device.description().ok()?.name().to_owned(),
            })
        })
        .collect())
}

#[derive(Debug, Serialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct InputFormat {
    pub channels: u16,
    pub rate: u32,
}

impl From<&crate::preferences::Preferences> for InputFormat {
    fn from(p: &crate::preferences::Preferences) -> Self {
        Self {
            channels: p.channels,
            rate: p.rate,
        }
    }
}
fn supported(r: &SupportedStreamConfigRange) -> bool {
    r.channels() > 0
        && r.min_sample_rate() > 0
        && matches!(
            r.sample_format(),
            Format::F32 | Format::F64 | Format::I16 | Format::I24 | Format::I32 | Format::U16
        )
}

fn formats(ranges: impl Iterator<Item = SupportedStreamConfigRange>) -> Vec<InputFormat> {
    let mut options = vec![];
    for r in ranges.filter(supported) {
        let low = r.min_sample_rate();
        let high = r.max_sample_rate();
        for rate in [
            low, 8000, 16000, 22050, 24000, 32000, 44100, 48000, 88200, 96000, 176400, 192000, high,
        ] {
            if (low..=high).contains(&rate) {
                options.push(InputFormat {
                    channels: r.channels(),
                    rate,
                })
            }
        }
    }
    options.sort();
    options.dedup();
    options
}

fn choose(
    ranges: impl Iterator<Item = SupportedStreamConfigRange>,
    preferred: InputFormat,
) -> Option<SupportedStreamConfig> {
    ranges
        .filter(supported)
        .map(|r| {
            let rate = preferred
                .rate
                .clamp(r.min_sample_rate(), r.max_sample_rate());
            r.with_sample_rate(rate)
        })
        .min_by_key(|r| {
            (
                r.channels() != preferred.channels,
                r.sample_rate().abs_diff(preferred.rate),
                r.channels(),
                r.sample_format().sample_size() < 3,
            )
        })
}

const OVERFLOW: u8 = 1;
const LOST: u8 = 2;

struct Sender {
    producer: HeapProd<f32>,
    channels: usize,
    fault: Arc<AtomicU8>,
    cursor: Arc<AtomicU64>,
}
impl Sender {
    fn send<T: cpal::Sample>(&mut self, data: &[T])
    where
        f32: cpal::FromSample<T>,
    {
        if self.fault.load(Ordering::Relaxed) != 0 {
            return;
        }
        if !data.len().is_multiple_of(self.channels) || self.producer.vacant_len() < data.len() {
            self.fault.store(OVERFLOW, Ordering::Release);
            return;
        }
        self.producer
            .push_iter(data.iter().map(|x| x.to_sample::<f32>()));
        self.cursor
            .fetch_add((data.len() / self.channels) as u64, Ordering::Release);
    }
    fn stream<T: cpal::SizedSample>(
        mut self,
        device: &cpal::Device,
        config: &cpal::StreamConfig,
    ) -> Result<cpal::Stream, cpal::BuildStreamError>
    where
        f32: cpal::FromSample<T>,
    {
        let fault = self.fault.clone();
        device.build_input_stream(
            config,
            move |data: &[T], _| self.send(data),
            move |_| fault.store(LOST, Ordering::Release),
            None,
        )
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Identity {
    pub id: String,
    pub name: String,
}
impl Identity {
    fn matches(&self, device: &cpal::Device) -> bool {
        device.id().is_ok_and(|v| v.to_string() == self.id)
            && device.description().is_ok_and(|d| d.name() == self.name)
    }
    pub fn available(&self, rate: u32, channels: u16, format: &str) -> bool {
        cpal::default_host()
            .input_devices()
            .is_ok_and(|mut devices| {
                devices.any(|device| {
                    self.matches(&device)
                        && device.supported_input_configs().is_ok_and(|mut ranges| {
                            ranges.any(|r| {
                                r.channels() == channels
                                    && (r.min_sample_rate()..=r.max_sample_rate()).contains(&rate)
                                    && r.sample_format().to_string() == format
                            })
                        })
                })
            })
    }
}

pub struct Capture {
    pub(crate) identity: Option<Identity>,
    stream: Option<cpal::Stream>,
    fault: Arc<AtomicU8>,
    consumer: HeapCons<f32>,
    pub(crate) cursor: Arc<AtomicU64>,
    pub rate: u32,
    pub channels: u16,
    pub format: String,
}
impl Capture {
    pub fn open(id: &str, preferred: InputFormat) -> Result<Self, String> {
        Self::open_matching(id, preferred, None)
    }
    pub(crate) fn open_matching(
        id: &str,
        preferred: InputFormat,
        original: Option<&(Identity, String)>,
    ) -> Result<Self, String> {
        let device = cpal::default_host()
            .input_devices()
            .map_err(|e| e.to_string())?
            .find(|d| d.id().is_ok_and(|v| v.to_string() == id))
            .ok_or("Selected microphone unavailable")?;
        let identity = Identity {
            id: id.to_owned(),
            name: device
                .description()
                .map_err(|e| e.to_string())?
                .name()
                .to_owned(),
        };
        if original.is_some_and(|(source, _)| source != &identity) {
            return Err("Reconnect the original microphone.".into());
        }
        let config = choose(
            device
                .supported_input_configs()
                .map_err(|e| e.to_string())?
                .filter(|r| {
                    original.is_none_or(|(_, format)| {
                        r.channels() == preferred.channels
                            && (r.min_sample_rate()..=r.max_sample_rate()).contains(&preferred.rate)
                            && r.sample_format().to_string() == *format
                    })
                }),
            preferred,
        )
        .ok_or("No supported microphone format")?;
        let channels = config.channels();
        let rate = config.sample_rate();
        let (producer, consumer) = HeapRb::new(rate as usize * channels as usize).split();
        let fault = Arc::new(AtomicU8::new(0));
        let cursor = Arc::new(AtomicU64::new(0));
        let sender = Sender {
            producer,
            channels: channels.into(),
            fault: fault.clone(),
            cursor: cursor.clone(),
        };
        let settings = config.config();
        let stream = match config.sample_format() {
            Format::F32 => sender.stream::<f32>(&device, &settings),
            Format::F64 => sender.stream::<f64>(&device, &settings),
            Format::I16 => sender.stream::<i16>(&device, &settings),
            Format::I24 => sender.stream::<cpal::I24>(&device, &settings),
            Format::I32 => sender.stream::<i32>(&device, &settings),
            Format::U16 => sender.stream::<u16>(&device, &settings),
            _ => return Err("Unsupported sample format".into()),
        }
        .map_err(|e| format!("Cannot open microphone: {e}"))?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Self {
            identity: Some(identity),
            stream: Some(stream),
            fault,
            cursor,
            consumer,
            rate,
            channels,
            format: config.sample_format().to_string(),
        })
    }

    pub(crate) fn close(&mut self) {
        // Release the producer before draining all frames already accepted.
        drop(self.stream.take());
    }

    pub fn read(&mut self, buffer: &mut [f32]) -> Result<usize, String> {
        let fault = self.fault.load(Ordering::Acquire);
        let n = buffer.len().min(self.consumer.occupied_len());
        if n > 0 {
            return Ok(self
                .consumer
                .pop_slice(&mut buffer[..n - n % self.channels as usize]));
        }
        match fault {
            OVERFLOW => {
                Err("Input buffer overflow. The last audio block could not be captured.".into())
            }
            LOST => Err("Microphone disconnected or input stream failed.".into()),
            _ => Ok(0),
        }
    }

    #[cfg(test)]
    pub(crate) fn accelerated() -> (Self, impl FnMut(&[f32])) {
        let (producer, consumer) = HeapRb::new(48000).split();
        let cursor = Arc::new(AtomicU64::new(0));
        let fault = Arc::new(AtomicU8::new(0));
        let mut sender = Sender {
            producer,
            cursor: cursor.clone(),
            channels: 1,
            fault: fault.clone(),
        };
        (
            Self {
                identity: None,
                stream: None,
                consumer,
                cursor,
                fault,
                rate: 48000,
                channels: 1,
                format: "f32".into(),
            },
            move |data| sender.send(data),
        )
    }
    #[cfg(test)]
    pub(crate) fn synthetic(
        rate: u32,
        channels: u16,
        data: &[f32],
        capacity: usize,
        lost: bool,
    ) -> Self {
        let (producer, consumer) = HeapRb::new(capacity).split();
        let fault = Arc::new(AtomicU8::new(0));
        let cursor = Arc::new(AtomicU64::new(0));
        let mut sender = Sender {
            producer,
            channels: channels.into(),
            fault: fault.clone(),
            cursor: cursor.clone(),
        };
        for frame in data.chunks(channels.into()) {
            sender.send(frame);
        }
        if lost {
            fault.store(LOST, Ordering::Release);
        }
        Self {
            identity: None,
            stream: None,
            consumer,
            fault,
            cursor,
            rate,
            channels,
            format: "f32".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn range(ch: u16, min: u32, max: u32) -> SupportedStreamConfigRange {
        SupportedStreamConfigRange::new(
            ch,
            min,
            max,
            cpal::SupportedBufferSize::Unknown,
            Format::F32,
        )
    }
    #[test]
    fn prefers_mono_48k_and_falls_back_to_available_formats() {
        let stereo = range(2, 44100, 44100);
        let mono = range(1, 32000, 96000);
        let default = InputFormat {
            channels: 1,
            rate: 48000,
        };
        let preferred = InputFormat {
            channels: 2,
            rate: 44100,
        };
        let choices = formats([mono, stereo, mono].into_iter());
        assert!(choices.contains(&preferred) && choices.contains(&default));
        assert!(!choices.contains(&InputFormat {
            channels: 2,
            rate: 48000
        }));
        let selected = choose([mono, stereo].into_iter(), preferred).unwrap();
        assert_eq!((selected.channels(), selected.sample_rate()), (2, 44100));
        let selected = choose([stereo, mono].into_iter(), default).unwrap();
        assert_eq!((selected.channels(), selected.sample_rate()), (1, 48000));
        assert_eq!(
            choose([stereo].into_iter(), default).unwrap().sample_rate(),
            44100
        );
        assert!(choose(std::iter::empty(), default).is_none());
    }
    #[test]
    fn overflow_never_publishes_partial_stereo_frames() {
        let (producer, mut consumer) = HeapRb::new(4).split();
        let mut tx = Sender {
            producer,
            channels: 2,
            fault: Arc::default(),
            cursor: Arc::default(),
        };
        tx.send(&[16384i16, -16384]);
        tx.send(&[1f32, 2., 3., 4.]);
        assert_eq!(tx.cursor.load(Ordering::Acquire), 1);
        assert_eq!(tx.fault.load(Ordering::Acquire), OVERFLOW);
        let mut out = [0.; 4];
        assert_eq!(consumer.pop_slice(&mut out), 2);
        assert_eq!(out, [0.5, -0.5, 0., 0.]);
    }
}
