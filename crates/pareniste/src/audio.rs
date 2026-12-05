//! Jednoduchy mixer samplu pres cpal. Kdyz zvukovy vystup neni, prehravac jede dal bez zvuku.

use std::cell::Cell;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use machina_core::sound::Sample;

struct Voice {
    sample: Arc<Sample>,
    pos: f64,
    volume: f32,
}

pub struct Audio {
    voices: Arc<Mutex<Vec<Voice>>>,
    stream: Option<cpal::Stream>,
    /// Vystup je uspany (v tichu a klidu se nebudi 172x za sekundu kvuli nulam).
    asleep: Cell<bool>,
    /// Posledni zvuk nebo udalost; po `SLEEP_AFTER` bez nich se vystup uspi.
    active_at: Cell<Instant>,
    /// Zpozdeni vystupu az do reproduktoru (ms), zjistene z PipeWire (`query_latency`).
    latency: Arc<AtomicU32>,
    latency_at: Cell<Option<Instant>>,
}

impl Audio {
    pub fn new() -> Self {
        let voices: Arc<Mutex<Vec<Voice>>> = Arc::default();
        let stream = Self::open(voices.clone());
        if stream.is_none() {
            eprintln!("zvuk: vystup neni k dispozici, pokracuju bez zvuku");
        }
        let a = Self {
            voices,
            stream,
            asleep: Cell::new(false),
            active_at: Cell::new(Instant::now()),
            latency: Arc::default(),
            latency_at: Cell::new(None),
        };
        a.refresh_latency();
        a
    }

    /// Zpozdeni zvukoveho vystupu az do reproduktoru (ms). Reproduktory notebooku temer nic,
    /// bluetooth sluchatka kolem 200 ms. Rucne: `PARENISTE_AUDIO_LATENCY_MS`.
    pub fn latency_ms(&self) -> u32 {
        self.latency.load(Ordering::Relaxed)
    }

    /// Zjistit zpozdeni znovu ve vlakne na pozadi (vystup se mohl zmenit, napr. pripojena
    /// sluchatka); nejvys jednou za 2 s.
    fn refresh_latency(&self) {
        if self.stream.is_none() || self.latency_at.get().is_some_and(|t| t.elapsed() < Duration::from_secs(2)) {
            return;
        }
        self.latency_at.set(Some(Instant::now()));
        let out = self.latency.clone();
        std::thread::spawn(move || {
            let ms = std::env::var("PARENISTE_AUDIO_LATENCY_MS").ok().and_then(|v| v.parse().ok()).or_else(query_latency);
            if let Some(ms) = ms {
                out.store(ms, Ordering::Relaxed);
                if std::env::var_os("PARENISTE_AUDIO_DEBUG").is_some() {
                    eprintln!("zvuk: zpozdeni vystupu {ms} ms");
                }
            }
        });
    }

    /// Jak dlouho po posledni udalosti nebo zvuku zustava vystup vzhuru.
    pub const SLEEP_AFTER: Duration = Duration::from_secs(2);

    /// Probudit vystup: pri kazde udalosti (mys, klavesa, kolecko) a pred kazdym zvukem.
    /// Naraz vznika jen pri pohybu stranky, a ten vzdy zacina udalosti, takze vystup je
    /// v te chvili uz vzhuru.
    pub fn wake(&self) {
        self.active_at.set(Instant::now());
        if self.asleep.get() {
            self.refresh_latency();
        }
        if self.asleep.get()
            && let Some(s) = &self.stream
        {
            let t = Instant::now();
            let ok = s.play().is_ok();
            self.asleep.set(!ok);
            if std::env::var_os("PARENISTE_AUDIO_DEBUG").is_some() {
                eprintln!("zvuk: probuzeni {:.2} ms", t.elapsed().as_secs_f64() * 1000.0);
            }
        }
    }

    /// Uspat vystup, kdyz uz nic nehraje a dlouho se nic nedeje. Vraci, kdy se ma zkusit znovu
    /// (`None` = spi nebo neni vystup).
    pub fn sleep_if_idle(&self) -> Option<Instant> {
        let s = self.stream.as_ref().filter(|_| !self.asleep.get())?;
        let playing = self.voices.lock().is_ok_and(|v| !v.is_empty());
        if playing {
            self.active_at.set(Instant::now());
        }
        let at = self.active_at.get() + Self::SLEEP_AFTER;
        if Instant::now() < at {
            return Some(at);
        }
        if s.pause().is_ok() {
            self.asleep.set(true);
            if std::env::var_os("PARENISTE_AUDIO_DEBUG").is_some() {
                eprintln!("zvuk: uspano");
            }
            None
        } else {
            // zarizeni pauzu neumi: zustane vzhuru, uz se nezkousi
            self.active_at.set(Instant::now() + Duration::from_secs(3600));
            None
        }
    }

    /// Maly pevny buffer: zvuk (naraz na kraj, kliky) ma jit soucasne s obrazem. Vychozi velikost
    /// pres ALSA a PipeWire dela zpozdeni stovek milisekund. Kdyz zarizeni maly buffer neumi,
    /// pouzije se vychozi.
    const BUFFER_FRAMES: u32 = 256;

    fn open(voices: Arc<Mutex<Vec<Voice>>>) -> Option<cpal::Stream> {
        let device = cpal::default_host().default_output_device()?;
        let supported = device.default_output_config().ok()?;
        let small = match supported.buffer_size() {
            cpal::SupportedBufferSize::Range { min, max } => Some(Self::BUFFER_FRAMES.clamp(*min, *max)),
            cpal::SupportedBufferSize::Unknown => Some(Self::BUFFER_FRAMES),
        };
        let mut config: cpal::StreamConfig = supported.into();
        if let Some(n) = small.filter(|_| std::env::var_os("PARENISTE_AUDIO_DEFAULT").is_none()) {
            config.buffer_size = cpal::BufferSize::Fixed(n);
        }
        Self::build(&device, config.clone(), voices.clone()).or_else(|| {
            config.buffer_size = cpal::BufferSize::Default;
            Self::build(&device, config, voices)
        })
    }

    fn build(device: &cpal::Device, config: cpal::StreamConfig, voices: Arc<Mutex<Vec<Voice>>>) -> Option<cpal::Stream> {
        let out_rate = f64::from(config.sample_rate.0);
        let channels = usize::from(config.channels);
        let debug = std::env::var_os("PARENISTE_AUDIO_DEBUG").is_some();
        let mut reported = 0u32;
        let stream = device
            .build_output_stream(
                &config,
                move |buf: &mut [f32], info: &cpal::OutputCallbackInfo| {
                    if debug && reported < 5 {
                        reported += 1;
                        let ts = info.timestamp();
                        if let Some(lat) = ts.playback.duration_since(&ts.callback) {
                            eprintln!("zvuk: buffer {} vzorku, latence {:.1} ms", buf.len() / channels, lat.as_secs_f64() * 1000.0);
                        }
                    }
                    buf.fill(0.0);
                    let Ok(mut vs) = voices.lock() else { return };
                    for frame in buf.chunks_mut(channels) {
                        let mut s = 0.0;
                        for v in vs.iter_mut() {
                            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                            if let Some(&x) = v.sample.data.get(v.pos as usize) {
                                s += x * v.volume;
                            }
                            v.pos += f64::from(v.sample.rate) / out_rate;
                        }
                        frame.fill(s.clamp(-1.0, 1.0));
                    }
                    #[allow(clippy::cast_precision_loss)]
                    vs.retain(|v| v.pos < v.sample.data.len() as f64);
                },
                |e| eprintln!("zvuk: {e}"),
                None,
            )
            .ok()?;
        stream.play().ok()?;
        Some(stream)
    }

    pub fn play(&self, sample: &Arc<Sample>, volume: f32) {
        self.wake();
        if let Ok(mut vs) = self.voices.lock() {
            vs.push(Voice { sample: sample.clone(), pos: 0.0, volume });
        }
    }
}

/// Zpozdeni vychoziho vystupu podle PipeWire: parametr `Latency` uzlu (`wpctl inspect`
/// da cislo uzlu, `pw-cli enum-params` jeho zpozdeni v ns). Bluetooth sluchatka s kodekem AAC
/// hlasi 214 ms, reproduktory 0. Pridava se par ms vlastniho bufferu a kvanta PipeWire.
fn query_latency() -> Option<u32> {
    let run = |args: &[&str]| -> Option<String> {
        let o = Command::new(args[0]).args(&args[1..]).output().ok()?;
        o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
    };
    let inspect = run(&["wpctl", "inspect", "@DEFAULT_AUDIO_SINK@"])?;
    let id = inspect.split_whitespace().nth(1)?.trim_end_matches(',').to_owned();
    let params = run(&["pw-cli", "enum-params", &id, "Latency"])?;
    let ns = params
        .lines()
        .filter_map(|l| l.trim().strip_prefix("Long "))
        .filter_map(|v| v.trim().parse::<u64>().ok())
        .max()
        .unwrap_or(0);
    u32::try_from(ns / 1_000_000).ok().map(|ms| ms + 3)
}

#[cfg(test)]
mod tests {
    /// Za jak dlouho mixer zacne hrat novy zvuk: vzhuru vs. po uspani
    /// (`cargo test --release -p pareniste probuzeni -- --ignored --nocapture`).
    #[test]
    #[ignore = "mereni, otevira zvukove zarizeni"]
    fn probuzeni() {
        use std::time::{Duration, Instant};
        let a = super::Audio::new();
        let Some(n) = crate::assets::sound("!NARAZ.IFF") else { return };
        let start_ms = |a: &super::Audio| {
            let t = Instant::now();
            a.play(&n, 0.0);
            loop {
                if a.voices.lock().unwrap().first().is_none_or(|v| v.pos > 0.0) {
                    return t.elapsed().as_secs_f64() * 1000.0;
                }
                std::thread::sleep(Duration::from_micros(100));
            }
        };
        for _ in 0..5 {
            std::thread::sleep(Duration::from_millis(300));
            let awake = start_ms(&a);
            a.voices.lock().unwrap().clear();
            a.active_at.set(Instant::now() - super::Audio::SLEEP_AFTER);
            assert!(a.sleep_if_idle().is_none() && a.asleep.get());
            std::thread::sleep(Duration::from_millis(300));
            let slept = start_ms(&a);
            a.voices.lock().unwrap().clear();
            eprintln!("zacatek zvuku: vzhuru {awake:.1} ms, po uspani {slept:.1} ms");
        }
    }


    /// Latence zvukoveho vystupu (`PARENISTE_AUDIO_DEBUG=1 cargo test --release -p pareniste latence -- --ignored --nocapture`).
    #[test]
    #[ignore = "mereni, otevira zvukove zarizeni"]
    fn latence() {
        let a = super::Audio::new();
        // behem mereni hraje potichu naraz dokola, at je proud aktivni
        let hold: u64 = std::env::var("PARENISTE_AUDIO_HOLD").ok().and_then(|v| v.parse().ok()).unwrap_or(400);
        if let Some(n) = crate::assets::sound("!NARAZ.IFF") {
            for _ in 0..hold / 150 {
                a.play(&n, 0.05);
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
            return;
        }
        // PARENISTE_AUDIO_HOLD = jak dlouho drzet vystup otevreny (ms), at se da zmerit zvenku (pw-top)
        let hold = std::env::var("PARENISTE_AUDIO_HOLD").ok().and_then(|v| v.parse().ok()).unwrap_or(400);
        std::thread::sleep(std::time::Duration::from_millis(hold));
    }
}
