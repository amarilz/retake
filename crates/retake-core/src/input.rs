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
    pub wav: Option<crate::raw::WavFormat>,
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

fn listed(id: &str) -> bool {
    !cfg!(target_os = "linux") || linux::listed(id)
}

fn display_name(id: &str, name: &str) -> String {
    if cfg!(target_os = "linux") {
        linux::name(id, name).to_owned()
    } else {
        name.to_owned()
    }
}

/// ALSA lists every card several times through plugins (`hw`, `dsnoop`,
/// `front`, ...) and adds PCMs that are not microphones. Show the PipeWire or
/// PulseAudio `default` PCM, which follows the system sound settings and
/// reaches Bluetooth inputs, plus one format-converting `plughw` entry per
/// card. A saved selection of a hidden id shows as unavailable until the
/// user picks a listed input.
mod linux {
    pub const SYSTEM_INPUT: &str = "Input selected in system sound settings";

    pub fn listed(id: &str) -> bool {
        let Some(pcm) = id.strip_prefix("alsa:") else {
            return false;
        };
        pcm == "default"
            || pcm.strip_prefix("plughw:CARD=").is_some_and(|card| {
                card.split(',').next().is_some_and(|name| {
                    !name.is_empty() && !name.bytes().all(|b| b.is_ascii_digit())
                })
            })
    }

    pub fn name<'a>(id: &str, name: &'a str) -> &'a str {
        if id == "alsa:default" {
            SYSTEM_INPUT
        } else {
            name
        }
    }
}

/// Device ids with their default flag, without probing formats, so polling
/// stays cheap and never opens a stream.
pub fn snapshot() -> Result<Vec<(String, bool)>, String> {
    let host = cpal::default_host();
    let default = host.default_input_device().and_then(|d| d.id().ok());
    let devices = host.input_devices().map_err(|e| e.to_string())?;
    Ok(devices
        .filter_map(|device| {
            let id = device.id().ok()?;
            let shown = id.to_string();
            listed(&shown).then(|| (shown, Some(&id) == default.as_ref()))
        })
        .collect())
}

pub fn inputs() -> Result<Vec<Input>, String> {
    let host = cpal::default_host();
    let default = host.default_input_device().and_then(|d| d.id().ok());
    let devices = host.input_devices().map_err(|e| e.to_string())?;
    Ok(devices
        .filter_map(|device| {
            let id = device.id().ok()?;
            let shown = id.to_string();
            if !listed(&shown) {
                return None;
            }
            Some(Input {
                wav: device
                    .supported_input_configs()
                    .ok()
                    .and_then(|ranges| choose(ranges, DEFAULT_INPUT))
                    .map(|config| {
                        crate::raw::WavFormat::new(config.sample_rate(), config.channels())
                    }),
                is_default: Some(&id) == default.as_ref(),
                name: display_name(&shown, device.description().ok()?.name()),
                id: shown,
            })
        })
        .collect())
}

#[derive(Debug, Serialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct InputFormat {
    pub channels: u16,
    pub rate: u32,
}

pub const DEFAULT_INPUT: InputFormat = InputFormat {
    rate: 48000,
    channels: 1,
};

fn supported(r: &SupportedStreamConfigRange) -> bool {
    r.channels() > 0
        && r.min_sample_rate() > 0
        && matches!(
            r.sample_format(),
            Format::F32 | Format::F64 | Format::I16 | Format::I24 | Format::I32 | Format::U16
        )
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

#[derive(Clone, Default)]
pub(crate) struct Wake(Arc<std::sync::OnceLock<crate::wake::Unparker>>);

impl Wake {
    pub fn register(&self, worker: &crate::wake::Parker) {
        self.0.get_or_init(|| worker.unparker());
    }
    fn notify(&self) {
        if let Some(worker) = self.0.get() {
            worker.unpark();
        }
    }
}

struct Sender {
    wake: Wake,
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
            self.wake.notify();
            return;
        }
        self.producer
            .push_iter(data.iter().map(|x| x.to_sample::<f32>()));
        self.cursor
            .fetch_add((data.len() / self.channels) as u64, Ordering::Release);
        self.wake.notify();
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
        let wake = self.wake.clone();
        device.build_input_stream(
            config,
            move |data: &[T], _| self.send(data),
            move |_| {
                fault.store(LOST, Ordering::Release);
                wake.notify();
            },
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
    pub(crate) wake: Wake,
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
        let wake = Wake::default();
        let cursor = Arc::new(AtomicU64::new(0));
        let sender = Sender {
            wake: wake.clone(),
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
            wake,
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
        let wake = Wake::default();
        let cursor = Arc::new(AtomicU64::new(0));
        let fault = Arc::new(AtomicU8::new(0));
        let mut sender = Sender {
            wake: wake.clone(),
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
                wake,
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
        let wake = Wake::default();
        let cursor = Arc::new(AtomicU64::new(0));
        let mut sender = Sender {
            wake: wake.clone(),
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
            wake,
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
    #[test]
    fn linux_list_keeps_the_system_input_and_one_entry_per_card() {
        let ids = [
            "alsa:null",
            "alsa:pipewire",
            "alsa:pulse",
            "alsa:default",
            "alsa:hw:CARD=PCH,DEV=0",
            "alsa:plughw:CARD=PCH,DEV=0",
            "alsa:sysdefault:CARD=PCH",
            "alsa:front:CARD=PCH,DEV=0",
            "alsa:dsnoop:CARD=PCH,DEV=0",
            "alsa:hw:CARD=0,DEV=0",
            "alsa:plughw:CARD=0,DEV=0",
            "alsa:plughw:CARD=Earbuds,DEV=0",
            "jack:system",
        ];
        let visible: Vec<_> = ids.into_iter().filter(|id| linux::listed(id)).collect();
        assert_eq!(
            visible,
            [
                "alsa:default",
                "alsa:plughw:CARD=PCH,DEV=0",
                "alsa:plughw:CARD=Earbuds,DEV=0"
            ]
        );
    }
    #[test]
    fn linux_system_input_gets_a_readable_name() {
        assert_eq!(
            linux::name(
                "alsa:default",
                "Default ALSA Output (currently PipeWire Media Server)"
            ),
            linux::SYSTEM_INPUT
        );
        assert_eq!(
            linux::name(
                "alsa:plughw:CARD=PCH,DEV=0",
                "HDA Intel PCH, ALC3204 Analog"
            ),
            "HDA Intel PCH, ALC3204 Analog"
        );
    }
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
        let mono = range(1, 32000, 96000);
        let cd = range(1, 44100, 44100);
        let stereo = range(2, 48000, 48000);
        for (options, expected) in [
            (vec![stereo, mono], (1, 48000)),
            (vec![stereo, cd, range(1, 96000, 96000)], (1, 44100)),
            (vec![range(4, 48000, 48000), stereo], (2, 48000)),
            (vec![range(2, 32000, 44100)], (2, 44100)),
        ] {
            let config = choose(options.into_iter(), DEFAULT_INPUT).unwrap();
            assert_eq!((config.channels(), config.sample_rate()), expected);
            let wav = crate::raw::WavFormat::new(config.sample_rate(), config.channels());
            assert_eq!(wav.bits, 24);
            assert_eq!(wav.fallback, expected != (1, 48000));
        }
        assert!(choose(std::iter::empty(), DEFAULT_INPUT).is_none());
    }
    #[test]
    fn overflow_never_publishes_partial_stereo_frames() {
        let (producer, mut consumer) = HeapRb::new(4).split();
        let mut tx = Sender {
            wake: Wake::default(),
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
