//! Kanti Tiny English text to speech in 254 KB, engine included.
//!
//! Safe, thread-safe Rust wrapper around `kanti-tts-sys`. All calls to the static
//! C99 engine are serialised behind an internal mutex.

use std::ffi::{c_int, c_void, CString};
use std::fmt;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::slice;
use std::sync::{Mutex, Once};
use std::thread::{self, JoinHandle};

pub const SAMPLE_RATE: u32 = kanti_tts_sys::KT_SAMPLE_RATE;
pub const DEFAULT_SEED: u32 = kanti_tts_sys::KT_DEFAULT_SEED;
pub const HOP: usize = kanti_tts_sys::KT_HOP;

static ENGINE_LOCK: Mutex<()> = Mutex::new(());
static INIT_ONCE: Once = Once::new();

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    EmptyText,
    InteriorNul,
    Unspeakable,
    Aborted,
    Io(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::EmptyText => write!(f, "text must not be empty"),
            Error::InteriorNul => write!(f, "text contains an interior NUL byte"),
            Error::Unspeakable => write!(f, "text produced no speakable phonemes"),
            Error::Aborted => write!(f, "stream aborted by callback"),
            Error::Io(msg) => write!(f, "i/o error: {msg}"),
        }
    }
}

impl std::error::Error for Error {}

fn ensure_init() {
    INIT_ONCE.call_once(|| unsafe {
        kanti_tts_sys::kt_init();
    });
}

/// Optional warm-up that unpacks voice tables once behind the internal lock.
pub fn init() {
    let _guard = ENGINE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    ensure_init();
}

/// Stream 24 kHz mono signed 16-bit PCM chunks (up to 192 samples per call).
/// Return `true` from `on_samples` to continue, or `false` to stop early (`Error::Aborted`).
pub fn stream<F>(text: &str, seed: Option<u32>, mut on_samples: F) -> Result<usize, Error>
where
    F: FnMut(&[i16]) -> bool,
{
    if text.trim().is_empty() {
        return Err(Error::EmptyText);
    }
    let ctext = CString::new(text).map_err(|_| Error::InteriorNul)?;
    let eff_seed = match seed {
        Some(0) | None => DEFAULT_SEED,
        Some(s) => s,
    };

    struct State<'a, F: FnMut(&[i16]) -> bool> {
        cb: &'a mut F,
        aborted: bool,
        emitted: usize,
        panic: Option<Box<dyn std::any::Any + Send>>,
    }

    unsafe extern "C" fn trampoline<F: FnMut(&[i16]) -> bool>(
        pcm: *const i16,
        n: c_int,
        user: *mut c_void,
    ) {
        let st = &mut *(user as *mut State<'_, F>);
        if st.aborted || st.panic.is_some() || n <= 0 {
            return;
        }
        let chunk = slice::from_raw_parts(pcm, n as usize);
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (st.cb)(chunk))) {
            Ok(true) => st.emitted += n as usize,
            Ok(false) => st.aborted = true,
            Err(payload) => {
                st.panic = Some(payload);
                st.aborted = true;
            }
        }
    }

    let mut state = State {
        cb: &mut on_samples,
        aborted: false,
        emitted: 0,
        panic: None,
    };

    let _guard = ENGINE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    ensure_init();
    let r = unsafe {
        kanti_tts_sys::kt_say(
            ctext.as_ptr(),
            eff_seed,
            Some(trampoline::<F>),
            (&mut state as *mut State<'_, F>).cast::<c_void>(),
        )
    };
    drop(_guard);

    if let Some(payload) = state.panic {
        std::panic::resume_unwind(payload);
    }

    if state.aborted {
        return Err(Error::Aborted);
    }
    if r <= 0 {
        return Err(Error::Unspeakable);
    }
    Ok(state.emitted)
}

/// Synthesize full 24 kHz mono signed 16-bit PCM samples using `DEFAULT_SEED`.
pub fn say(text: &str) -> Result<Vec<i16>, Error> {
    say_with_seed(text, DEFAULT_SEED)
}

/// Synthesize full 24 kHz mono signed 16-bit PCM samples with an explicit seed.
pub fn say_with_seed(text: &str, seed: u32) -> Result<Vec<i16>, Error> {
    let mut pcm = Vec::with_capacity(48_000);
    stream(text, Some(seed), |chunk| {
        pcm.extend_from_slice(chunk);
        true
    })?;
    Ok(pcm)
}

/// Synthesize a complete 24 kHz mono 16-bit little-endian WAV buffer using `DEFAULT_SEED`.
pub fn wav(text: &str) -> Result<Vec<u8>, Error> {
    wav_with_seed(text, DEFAULT_SEED)
}

/// Synthesize a complete 24 kHz mono 16-bit little-endian WAV buffer with an explicit seed.
pub fn wav_with_seed(text: &str, seed: u32) -> Result<Vec<u8>, Error> {
    let pcm = say_with_seed(text, seed)?;
    let data_bytes = (pcm.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36u32 + data_bytes).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for s in pcm {
        out.extend_from_slice(&s.to_le_bytes());
    }
    Ok(out)
}

/// Synthesize speech and write a WAV file atomically via a `.part` file.
pub fn wav_to_file(text: &str, path: impl AsRef<Path>) -> Result<(), Error> {
    let bytes = wav(text)?;
    let path = path.as_ref();
    let mut part = path.as_os_str().to_os_string();
    part.push(".part");
    let part_path = Path::new(&part);
    fs::write(part_path, &bytes).map_err(|e| Error::Io(e.to_string()))?;
    fs::rename(part_path, path).map_err(|e| {
        let _ = fs::remove_file(part_path);
        Error::Io(e.to_string())
    })
}

/// Synthesize and play speech asynchronously on a background thread using the OS audio player.
pub fn speak(text: &str) -> Result<JoinHandle<Result<(), Error>>, Error> {
    let wav_bytes = wav(text)?;
    Ok(thread::spawn(move || {
        let tmp = std::env::temp_dir().join(format!("kanti-{}.wav", std::process::id()));
        fs::write(&tmp, &wav_bytes).map_err(|e| Error::Io(e.to_string()))?;
        let players: &[(&str, &[&str])] = &[
            ("afplay", &[]),
            ("paplay", &[]),
            ("aplay", &["-q"]),
        ];
        for (prog, args) in players {
            if let Ok(st) = Command::new(prog).args(*args).arg(&tmp).status() {
                let _ = fs::remove_file(&tmp);
                return if st.success() {
                    Ok(())
                } else {
                    Err(Error::Io(format!("{prog} exited with {st}")))
                };
            }
        }
        let _ = fs::remove_file(&tmp);
        Err(Error::Io("no platform audio player found (afplay, paplay, aplay)".into()))
    }))
}
