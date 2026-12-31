//! The clicks of the dials. Those of the time are made here: a few tones
//! that die away within a few hundredths of a second, as metal does under a
//! finger. Those of the date are a recording, `assets/sound/tick.m4a`.

use std::cell::OnceCell;
use std::f32::consts::TAU;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use super::feel::Click;

/// The speaker is let go when nothing clicked for this long.
const IDLE: Duration = Duration::from_secs(4);
const RETRY: Duration = Duration::from_secs(10);
const LATE: Duration = Duration::from_millis(80);

enum Ask {
    Wake,
    Play(Click, Instant),
}

/// Its thread starts with the first use.
#[derive(Default)]
pub struct Sound(OnceCell<Sender<Ask>>);

impl Sound {
    fn send(&self, ask: Ask) {
        let sender = self.0.get_or_init(|| {
            let (sender, asks) = channel();
            let thread = thread::Builder::new().name("clicks".into());
            thread.spawn(move || run(asks)).ok();
            sender
        });
        sender.send(ask).ok();
    }

    pub fn wake(&self) {
        self.send(Ask::Wake);
    }

    pub fn play(&self, click: Click) {
        self.send(Ask::Play(click, Instant::now()));
    }
}

/// Clicks that sound now, and how far each has come.
#[derive(Default)]
struct Mix(Vec<(Arc<[f32]>, usize)>);

impl Mix {
    fn next(&mut self) -> f32 {
        let mut sum = 0.;
        self.0.retain_mut(|(wave, at)| {
            sum += wave[*at];
            *at += 1;
            *at < wave.len()
        });
        sum.clamp(-1., 1.)
    }
}

/// An open way to the speaker; dropping it closes it.
struct Speaker {
    mix: Arc<Mutex<Mix>>,
    waves: [Vec<Arc<[f32]>>; 3],
    /// Goes through the takes, so that no two clicks in a row are the same.
    turn: usize,
    _stream: output::Stream,
}

impl Speaker {
    fn open() -> Option<Self> {
        let mix = Arc::new(Mutex::new(Mix::default()));
        let (stream, rate) = output::open(mix.clone())
            .inspect_err(|error| eprintln!("calendar: sound: {error}"))
            .ok()?;
        Some(Speaker {
            mix,
            waves: [
                vec![wave(Click::Light, rate).into()],
                vec![wave(Click::Firm, rate).into()],
                takes(rate).into_iter().map(Arc::from).collect(),
            ],
            turn: 0,
            _stream: stream,
        })
    }
}

fn run(asks: Receiver<Ask>) {
    let mut speaker: Option<Speaker> = None;
    let mut failed: Option<Instant> = None;
    loop {
        let ask = match &speaker {
            Some(_) => asks.recv_timeout(IDLE),
            None => asks.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        let ask = match ask {
            Ok(ask) => ask,
            Err(RecvTimeoutError::Timeout) => {
                speaker = None;
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
        if speaker.is_none() && failed.is_none_or(|at| at.elapsed() > RETRY) {
            speaker = Speaker::open();
            failed = speaker.is_none().then(Instant::now);
        }
        if let (Some(speaker), Ask::Play(click, at)) = (&mut speaker, ask)
            && at.elapsed() < LATE
        {
            let waves = &speaker.waves[click as usize];
            let wave = waves[speaker.turn % waves.len()].clone();
            speaker.turn += 1;
            speaker.mix.lock().unwrap().0.push((wave, 0));
        }
    }
}

/// Six clicks cut out of the recording by `assets/sound/cut.py`.
const TAKES: &[u8] = include_bytes!("../../assets/sound/tick.wav");
/// How many samples each has, and how many there are in a second.
const LONG: usize = 720;
const TAKEN_AT: f32 = 48_000.;

/// The recorded clicks at `rate` samples a second.
fn takes(rate: u32) -> Vec<Vec<f32>> {
    let (_header, samples) = TAKES.split_at(44);
    let (samples, _) = samples.as_chunks::<2>();
    let samples = samples
        .iter()
        .map(|s| i16::from_le_bytes(*s) as f32 / 32768.);
    let samples: Vec<_> = samples.collect();
    let step = TAKEN_AT / rate as f32;
    let at_rate = |take: &[f32; LONG]| {
        let long = ((LONG - 1) as f32 / step) as usize;
        let sample = |i: usize| {
            let at = i as f32 * step;
            let (left, part) = (at as usize, at.fract());
            let right = take.get(left + 1).copied().unwrap_or(0.);
            take[left] * (1. - part) + right * part
        };
        (0..long).map(sample).collect()
    };
    samples.as_chunks().0.iter().map(at_rate).collect()
}

/// One click of the time at `rate` samples a second.
fn wave(click: Click, rate: u32) -> Vec<f32> {
    // How high a tone is, how loud, and the milliseconds it dies away in.
    let (tones, breath): (&[(f32, f32, f32)], f32) = match click {
        Click::Light => (
            &[(210., 0.05, 7.), (1150., 0.10, 4.), (2650., 0.035, 2.)],
            0.03,
        ),
        _ => (
            &[(150., 0.10, 14.), (820., 0.13, 6.), (1900., 0.045, 3.)],
            0.04,
        ),
    };
    let rate = rate as f32;
    let mut seed = 0x2545_F491_u32;
    let mut soft = 0.;
    (0..(rate * 0.07) as usize)
        .map(|i| {
            let t = i as f32 / rate;
            let ms = t * 1000.;
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let noise = seed as f32 / u32::MAX as f32 * 2. - 1.;
            soft += (noise - soft) * 0.35;
            let tone = |&(high, loud, dies): &(f32, f32, f32)| {
                (TAU * high * t).sin() * loud * (-ms / dies).exp()
            };
            let sum = tones.iter().map(tone).sum::<f32>() + soft * breath * (-ms / 1.2).exp();
            // A hard edge at the start would crackle.
            sum * (ms / 0.4).min(1.)
        })
        .collect()
}

#[cfg(target_os = "linux")]
mod output {
    use std::error::Error;
    use std::sync::{Arc, Mutex};

    use futures::executor::block_on;
    use pulseaudio::protocol::stream::{BufferAttr, StreamFlags};
    use pulseaudio::protocol::{ChannelMap, PlaybackStreamParams, SampleFormat, SampleSpec};
    use pulseaudio::{AsPlaybackSource, Client, PlaybackStream};

    use super::Mix;

    const RATE: u32 = 48_000;
    /// How far ahead the server asks for sound, in milliseconds.
    const AHEAD: u32 = 30;

    pub struct Stream {
        _stream: PlaybackStream,
        _client: Client,
    }

    pub fn open(mix: Arc<Mutex<Mix>>) -> Result<(Stream, u32), Box<dyn Error>> {
        let client = Client::from_env(c"NotBoring Calendar")?;
        let params = PlaybackStreamParams {
            sample_spec: SampleSpec {
                format: SampleFormat::Float32Le,
                channels: 1,
                sample_rate: RATE,
            },
            channel_map: ChannelMap::mono(),
            buffer_attr: BufferAttr {
                target_length: RATE / 1000 * AHEAD * 4,
                ..Default::default()
            },
            flags: StreamFlags {
                adjust_latency: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let fill = move |out: &mut [u8]| {
            let mut mix = mix.lock().unwrap();
            for sample in out.chunks_exact_mut(4) {
                sample.copy_from_slice(&mix.next().to_le_bytes());
            }
            out.len() / 4 * 4
        };
        let stream = block_on(client.create_playback_stream(params, fill.as_playback_source()))?;
        let stream = Stream {
            _stream: stream,
            _client: client,
        };
        Ok((stream, RATE))
    }
}

#[cfg(not(target_os = "linux"))]
mod output {
    use std::error::Error;
    use std::sync::{Arc, Mutex};

    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

    use super::Mix;

    pub type Stream = cpal::Stream;

    pub fn open(mix: Arc<Mutex<Mix>>) -> Result<(Stream, u32), Box<dyn Error>> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("no speaker")?;
        let config = device.default_output_config()?.config();
        let (rate, channels) = (config.sample_rate, config.channels as usize);
        let fill = move |out: &mut [f32], _: &cpal::OutputCallbackInfo| {
            let mut mix = mix.lock().unwrap();
            for frame in out.chunks_mut(channels) {
                frame.fill(mix.next());
            }
        };
        let trouble = |error| eprintln!("calendar: sound: {error}");
        let stream = device.build_output_stream(config, fill, trouble, None)?;
        stream.play()?;
        Ok((stream, rate))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peak(wave: &[f32]) -> f32 {
        wave.iter().fold(0., |top: f32, v| top.max(v.abs()))
    }

    #[test]
    fn a_click_is_soft_and_short() {
        let [light, firm] = [Click::Light, Click::Firm].map(|click| wave(click, 48_000));
        assert!(peak(&light) > 0.05 && peak(&light) < peak(&firm));
        assert!(peak(&firm) < 0.3, "{}", peak(&firm));
        for wave in [light, firm] {
            assert_eq!(wave[0], 0., "it does not start with a jump");
            assert!(peak(&wave[wave.len() - 480..]) < 0.003, "nor ends with one");
        }
    }

    #[test]
    fn the_recorded_clicks_are_whole() {
        for rate in [48_000, 44_100, 96_000] {
            let takes = takes(rate);
            assert_eq!(takes.len(), 6);
            for take in takes {
                let ms = take.len() as f32 * 1000. / rate as f32;
                assert!((14.8..15.1).contains(&ms), "{ms}");
                assert!((0.12..0.26).contains(&peak(&take)), "{}", peak(&take));
                assert!(take[0].abs() < 0.001);
                assert!(peak(&take[take.len() - 48..]) < 0.003);
                // The click itself comes at once.
                let early = take.len() / 10;
                assert_eq!(peak(&take[..early]), peak(&take));
            }
        }
    }

    #[test]
    fn clicks_sound_together_and_go_silent() {
        let one: Arc<[f32]> = wave(Click::Firm, 8_000).into();
        let mut mix = Mix(vec![(one.clone(), 0), (one.clone(), 1)]);
        assert_eq!(mix.next(), one[0] + one[1]);
        for _ in 0..one.len() {
            mix.next();
        }
        assert!(mix.0.is_empty());
        assert_eq!(mix.next(), 0.);
    }
}
