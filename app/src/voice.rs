//! In-memory voice input. The microphone is opened on a worker only in
//! response to the Dictate action. Canceling never writes a recording.
pub mod ducking;
mod speech;
use crate::transport::DATA;
use anyhow::{Context, Result, bail, ensure};
use cpal::{
    FromSample, Sample, SampleFormat, SizedSample,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
const HZ: u32 = 16_000;
const MAX_SECS: u64 = 300;
const MAX_BYTES: usize = HZ as usize * 2 * MAX_SECS as usize;
#[derive(Default)]
struct Sound {
    pcm: Vec<u8>,
    error: Option<String>,
    ready: bool,
    sealed: bool,
}
impl Sound {
    fn put(&mut self, x: f32) {
        if self.sealed || self.pcm.len() >= MAX_BYTES {
            return;
        }
        let sample = (x.clamp(-1., 1.) * i16::MAX as f32).round() as i16;
        self.pcm.extend_from_slice(&sample.to_le_bytes())
    }
}
// Average the source interval that contributes to each output sample.
// Framing and fractional time are retained across WASAPI callback boundaries.
struct Converter {
    source: u32,
    channels: usize,
    remain: u32,
    sum: f64,
}
impl Converter {
    fn new(source: u32, channels: usize) -> Self {
        Self {
            source,
            channels,
            remain: source,
            sum: 0.,
        }
    }
    fn push<S: Sample>(&mut self, buf: &[S], out: &mut Sound)
    where
        f32: FromSample<S>,
    {
        for frame in buf.chunks_exact(self.channels) {
            let mono =
                frame.iter().map(|v| v.to_sample::<f32>()).sum::<f32>() / self.channels as f32;
            let mut available = HZ;
            while available > 0 {
                let share = available.min(self.remain);
                available -= share;
                self.remain -= share;
                if mono.is_finite() {
                    self.sum += f64::from(mono) * f64::from(share)
                }
                if self.remain == 0 {
                    out.put((self.sum / f64::from(self.source)) as f32);
                    self.remain = self.source;
                    self.sum = 0.
                }
            }
        }
    }
}
type Buffer = Arc<Mutex<Sound>>;
fn listen<S: SizedSample>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    shared: Buffer,
) -> Result<cpal::Stream>
where
    f32: FromSample<S>,
{
    let status = shared.clone();
    let mut converter = Converter::new(config.sample_rate.0, config.channels as usize);
    Ok(device.build_input_stream(
        config,
        move |samples: &[S], _| {
            if let Ok(mut s) = shared.lock()
                && !s.sealed
            {
                converter.push(samples, &mut s)
            }
        },
        move |err| {
            if let Ok(mut s) = status.lock() {
                s.error = Some(err.to_string())
            }
        },
        None,
    )?)
}
fn microphone(shared: Buffer, stop: mpsc::Receiver<()>) -> Result<()> {
    let device = cpal::default_host()
        .default_input_device()
        .context("No microphone was found.")?;
    let config = device
        .default_input_config()
        .context("Windows could not open your microphone.")?;
    let format = config.sample_format();
    let params = config.config();
    ensure!(
        params.channels > 0 && (8000..=768000).contains(&params.sample_rate.0),
        "Unsupported microphone format."
    );
    if !matches!(stop.try_recv(), Err(mpsc::TryRecvError::Empty)) {
        return Ok(());
    }
    let stream = match format {
        SampleFormat::F32 => listen::<f32>(&device, &params, shared.clone()),
        SampleFormat::I16 => listen::<i16>(&device, &params, shared.clone()),
        SampleFormat::U16 => listen::<u16>(&device, &params, shared.clone()),
        SampleFormat::I32 => listen::<i32>(&device, &params, shared.clone()),
        SampleFormat::F64 => listen::<f64>(&device, &params, shared.clone()),
        _ => bail!("This microphone's sample format isn't supported."),
    }?;
    if !matches!(stop.try_recv(), Err(mpsc::TryRecvError::Empty)) {
        return Ok(());
    }
    let _duck = ducking::DuckGuard::acquire();
    stream.play()?;
    if let Ok(mut s) = shared.lock() {
        s.ready = true
    }
    let _ = stop.recv_timeout(Duration::from_secs(MAX_SECS));
    drop(stream);
    Ok(())
}
pub struct Recording {
    // Dropping the last sender also stops a recording during thread changes.
    _stop: mpsc::Sender<()>,
    shared: Buffer,
    started: Instant,
}
pub struct Snapshot {
    pub ready: bool,
    pub length: f32,
    pub bars: Vec<f32>,
    pub error: Option<String>,
    pub end: bool,
}
fn peaks(pcm: &[u8], count: usize) -> Vec<f32> {
    let mut bars = pcm
        .rchunks(1024)
        .take(count)
        .map(|part| {
            let (sum, n) = part
                .as_chunks::<2>()
                .0
                .iter()
                .map(|s| f32::from(i16::from_le_bytes([s[0], s[1]])) / 32768.)
                .fold((0., 0usize), |(sum, n), s| (sum + s * s, n + 1));
            ((sum / n.max(1) as f32).sqrt() * 4.).clamp(0., 1.)
        })
        .collect::<Vec<_>>();
    bars.reverse();
    bars
}
impl Recording {
    pub fn start() -> Result<Self> {
        #[cfg(debug_assertions)]
        if std::env::args().any(|a| a == "--qa") {
            bail!("Microphone disabled during preview.")
        }
        let shared = Arc::new(Mutex::new(Sound {
            pcm: Vec::with_capacity(MAX_BYTES),
            ..Default::default()
        }));
        let (tx, rx) = mpsc::channel();
        let data = shared.clone();
        std::thread::Builder::new()
            .name("voice capture".into())
            .spawn(move || {
                if let Err(e) = microphone(data.clone(), rx)
                    && let Ok(mut s) = data.lock()
                {
                    s.error = Some(format!("{e}"))
                }
            })?;
        Ok(Self {
            _stop: tx,
            shared,
            started: Instant::now(),
        })
    }
    pub fn view(&self, count: usize) -> Snapshot {
        let s = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        Snapshot {
            error: s.error.clone(),
            ready: s.ready,
            bars: peaks(&s.pcm, count),
            length: s.pcm.len() as f32 / 32000.,
            end: s.pcm.len() >= MAX_BYTES || self.started.elapsed().as_secs() >= MAX_SECS,
        }
    }
    pub fn finish(self) -> Result<Clip> {
        let mut state = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        state.sealed = true;
        if let Some(e) = state.error.take() {
            bail!("{e}")
        }
        ensure!(state.pcm.len() >= 6400, "Record at least a short phrase.");
        Ok(Clip(Arc::new(std::mem::take(&mut state.pcm))))
    }
    #[cfg(debug_assertions)]
    pub fn fixture() -> Self {
        let (tx, _rx) = mpsc::channel();
        let mut data = Sound {
            ready: true,
            ..Default::default()
        };
        for i in 0..HZ * 6 {
            let t = i as f32 / HZ as f32;
            data.put(
                (t * 1564.).sin()
                    * (0.11 * (t * 12.).sin()
                        + 0.048 * (t * 55.).cos()
                        + 0.07 * (t * 4.).sin()
                        + 0.1),
            )
        }
        Self {
            _stop: tx,
            shared: Arc::new(Mutex::new(data)),
            started: Instant::now(),
        }
    }
}
#[derive(Clone)]
pub struct Clip(Arc<Vec<u8>>);
impl Clip {
    pub fn recognize(&self, stop: Arc<AtomicBool>) -> Result<String> {
        if stop.load(Ordering::Relaxed) {
            bail!("Canceled.")
        }
        speech::transcribe(&self.0, &stop)
    }
    pub fn attach(&self) -> Result<PathBuf> {
        let folder = PathBuf::from(DATA).join("attachments");
        fs::create_dir_all(&folder)?;
        let path = folder.join(format!("Voice-{}.wav", uuid::Uuid::new_v4().simple()));
        let mut file = fs::File::create_new(&path)?;
        if let Err(e) = write_wave(&self.0, &mut file) {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err(e.into());
        }
        Ok(path)
    }
}
fn write_wave(data: &[u8], w: &mut impl Write) -> std::io::Result<()> {
    let n = data.len() as u32;
    w.write_all(b"RIFF")?;
    w.write_all(&(36 + n).to_le_bytes())?;
    w.write_all(b"WAVEfmt ")?;
    w.write_all(&16u32.to_le_bytes())?;
    w.write_all(&[1, 0, 1, 0])?;
    w.write_all(&HZ.to_le_bytes())?;
    w.write_all(&(HZ * 2).to_le_bytes())?;
    w.write_all(&[2, 0, 16, 0])?;
    w.write_all(b"data")?;
    w.write_all(&n.to_le_bytes())?;
    w.write_all(data)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn audio_conversion_and_waveform_are_independent_of_callback_sizes() {
        for source in [8000, 16000, 44100, 48000, 96000] {
            let mut a = Sound::default();
            let mut b = Sound::default();
            let frames = (0..source)
                .flat_map(|_| [0.25f32, 0.75])
                .collect::<Vec<_>>();
            Converter::new(source, 2).push(&frames, &mut a);
            let mut c = Converter::new(source, 2);
            for samples in frames.chunks(314) {
                c.push(samples, &mut b)
            }
            assert_eq!(a.pcm.len(), 32000);
            assert_eq!(a.pcm, b.pcm);
            assert!(
                a.pcm
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .all(|v| (i16::from_le_bytes([v[0], v[1]]) - 16384).abs() < 2)
            );
            assert_eq!(peaks(&a.pcm, 10), vec![1.; 10]);
            let mut wav = vec![];
            write_wave(&a.pcm, &mut wav).unwrap();
            assert_eq!(&wav[..4], b"RIFF");
            assert_eq!(wav.len(), 32044);
            assert_eq!(&wav[44..], &a.pcm);
            assert_eq!(&wav[24..28], &HZ.to_le_bytes())
        }
    }
    #[test]
    fn silent_input_and_cancel_are_handled_offline() {
        let silence = Clip(Arc::new(vec![0; 32000]));
        let cancel = Arc::new(AtomicBool::new(true));
        assert!(silence.recognize(cancel).is_err());
        assert_eq!(peaks(&silence.0, 16), vec![0.; 16]);
        assert!(speech::transcribe(&[0; 20], &AtomicBool::default()).is_err())
    }
}
