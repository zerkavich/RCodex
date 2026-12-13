//! Local SAPI recognition from a complete PCM buffer. The in-process recognizer
//! is always given an explicit memory stream before any grammar becomes active.
//! It never opens a microphone or delegates to Windows' online dictation UI.
use anyhow::{Context, Result, bail, ensure};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Media::{Audio::WAVEFORMATEX, Speech::*},
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
            CoTaskMemFree, CoUninitialize,
        },
        UI::Shell::SHCreateMemStream,
    },
    core::{GUID, IUnknown, Interface, PCWSTR, PWSTR},
};
#[link(name = "sapi", kind = "static")]
unsafe extern "C" {
    static SPDFID_WaveFormatEx: GUID;
}
struct Apartment;
impl Apartment {
    fn init() -> Result<Self> {
        // SAFETY: this apartment lives on a dedicated short-lived worker thread.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? }
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}
fn format() -> WAVEFORMATEX {
    WAVEFORMATEX {
        wFormatTag: 1,
        nChannels: 1,
        nSamplesPerSec: 16_000,
        nAvgBytesPerSec: 32_000,
        nBlockAlign: 2,
        wBitsPerSample: 16,
        cbSize: 0,
    }
}
fn read_event(event: SPEVENT, phrases: &mut Vec<String>) -> Result<bool> {
    let kind = event._bitfield & 0xffff;
    let ty = (event._bitfield as u32 >> 16) as i32;
    let ptr = event.lParam.0 as *mut std::ffi::c_void;
    if !ptr.is_null() {
        // SAFETY: SAPI GetEvents transfers one reference for token and
        // object values and transfers CoTaskMem allocations for strings.
        unsafe {
            if ty == SPET_LPARAM_IS_OBJECT.0 || ty == SPET_LPARAM_IS_TOKEN.0 {
                let object = IUnknown::from_raw(ptr);
                if kind == SPEI_RECOGNITION.0 {
                    let result: ISpRecoResult = object.cast()?;
                    let mut value = PWSTR::null();
                    result.GetText(0, SPPR_ALL_ELEMENTS.0 as u32, true, &mut value, None)?;
                    if !value.is_null() {
                        let line = value.to_string();
                        CoTaskMemFree(Some(value.0.cast()));
                        let line = line?;
                        if !line.trim().is_empty() {
                            phrases.push(line.trim().to_owned())
                        }
                    }
                }
            } else if ty == SPET_LPARAM_IS_POINTER.0 || ty == SPET_LPARAM_IS_STRING.0 {
                CoTaskMemFree(Some(ptr));
            }
        }
    }
    Ok(kind == SPEI_END_SR_STREAM.0)
}
pub(super) fn transcribe(pcm: &[u8], cancel: &AtomicBool) -> Result<String> {
    ensure!(
        pcm.len() >= 6_400 && pcm.len().is_multiple_of(2),
        "Record at least a short phrase."
    );
    let _com = Apartment::init()?;
    let mut phrases = vec![];
    // SAFETY: the stream, recognizer, context and grammar stay on this
    // worker in the same apartment. The memory stream copies the bytes.
    unsafe {
        let mem = SHCreateMemStream(Some(pcm)).context("Could not open the audio buffer.")?;
        let input: ISpStream = CoCreateInstance(&SpStream, None, CLSCTX_INPROC_SERVER)?;
        input.SetBaseStream(&mem, &SPDFID_WaveFormatEx, &format())?;
        let recognizer: ISpRecognizer =
            CoCreateInstance(&SpInprocRecognizer, None, CLSCTX_INPROC_SERVER)
                .context("Windows speech recognition is unavailable.")?;
        recognizer
            .SetInput(&input, true)
            .context("Windows could not open this recording.")?;
        let context = recognizer
            .CreateRecoContext()
            .context("Install a desktop speech recognition language in Windows.")?;
        context.SetNotifyWin32Event()?;
        // The SAPI SPFEI macro includes both reserved check bits.
        let mask = (1u64 << SPEI_RESERVED1.0)
            | (1u64 << SPEI_RESERVED2.0)
            | (1u64 << SPEI_RECOGNITION.0)
            | (1u64 << SPEI_END_SR_STREAM.0);
        context.SetInterest(mask, mask)?;
        let grammar = context.CreateGrammar(1)?;
        grammar
            .LoadDictation(PCWSTR::null(), SPLO_STATIC)
            .context("Windows dictation is unavailable in the current speech language.")?;
        grammar.SetDictationState(SPRS_ACTIVE)?;
        recognizer.SetRecoState(SPRST_ACTIVE)?;
        let began = Instant::now();
        'listen: loop {
            if cancel.load(Ordering::Relaxed) {
                bail!("Transcription canceled.")
            }
            ensure!(
                began.elapsed() < Duration::from_secs(25 + (pcm.len() as u64 / 32_000)),
                "Local transcription timed out."
            );
            context.WaitForNotifyEvent(150)?;
            loop {
                let mut event = SPEVENT::default();
                let mut count = 0;
                context.GetEvents(1, &mut event, &mut count)?;
                if count == 0 {
                    break;
                }
                if read_event(event, &mut phrases)? {
                    break 'listen;
                }
            }
        }
        let _ = grammar.SetDictationState(SPRS_INACTIVE);
        let _ = recognizer.SetRecoState(SPRST_INACTIVE_WITH_PURGE);
    }
    ensure!(
        !phrases.is_empty(),
        "No words recognized. Try again or attach the audio."
    );
    Ok(phrases.join(" "))
}
#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use windows::{
        Win32::System::Com::{STREAM_SEEK_END, STREAM_SEEK_SET},
        core::w,
    };
    // This fixture has no microphone or speaker input/output. TTS and the
    // recognizer both use memory streams.
    fn spoken() -> Result<Vec<u8>> {
        let _com = Apartment::init()?;
        unsafe {
            let output = SHCreateMemStream(None).context("Create a memory stream")?;
            let stream: ISpStream = CoCreateInstance(&SpStream, None, CLSCTX_INPROC_SERVER)?;
            stream.SetBaseStream(&output, &SPDFID_WaveFormatEx, &format())?;
            let voice: ISpVoice = CoCreateInstance(&SpVoice, None, CLSCTX_INPROC_SERVER)?;
            voice.SetOutput(&stream, true)?;
            voice.Speak(w!("Hello world. Please open the project folder."), 0, None)?;
            drop(voice);
            let mut n = 0;
            output.Seek(0, STREAM_SEEK_END, Some(&mut n))?;
            ensure!(
                n > 1000 && n < 2_000_000,
                "Unexpected synthesized length {n}"
            );
            output.Seek(0, STREAM_SEEK_SET, None)?;
            let mut pcm = vec![0u8; n as usize];
            let mut read = 0;
            output
                .Read(pcm.as_mut_ptr().cast(), n as u32, Some(&mut read))
                .ok()?;
            ensure!(n == read as u64);
            pcm.resize(pcm.len() + 32_000, 0);
            Ok(pcm)
        }
    }
    #[test]
    fn local_memory_recognition() {
        if std::env::var_os("CHECK_LOCAL_SPEECH").is_none() {
            return;
        }
        let pcm = spoken().unwrap();
        let text = transcribe(&pcm, &AtomicBool::new(false)).unwrap();
        eprintln!(
            "Local speech test transcribed {} bytes as {:?}",
            pcm.len(),
            text
        );
        assert!(text.chars().filter(|p| p.is_alphabetic()).count() >= 4);
    }
}
