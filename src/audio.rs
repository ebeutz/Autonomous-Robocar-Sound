//! Music playback and text-to-speech, shared by the web interface and the ROS 2 bridge.

use std::error::Error;
use std::fs::{self, DirBuilder, File};
use std::io::{BufReader, Write};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use rodio::mixer::Mixer;
use rodio::{Decoder, Player};

/// Longest text-to-speech message accepted, in characters.
pub const MAX_SPEECH_CHARS: usize = 300;
const AUDIO_EXTENSIONS: [&str; 3] = ["mp3", "wav", "ogg"];
const ESPEAK_TIMEOUT: Duration = Duration::from_secs(15);

/// Result of a command sent to the audio system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Accepted,
    SpeechRejected,
    SpeechInProgress,
    InvalidVolume,
    UnknownTrack,
    UnknownAction,
    PlaybackFailed,
}

impl Outcome {
    const ALL: [Outcome; 7] = [
        Outcome::Accepted,
        Outcome::SpeechRejected,
        Outcome::SpeechInProgress,
        Outcome::InvalidVolume,
        Outcome::UnknownTrack,
        Outcome::UnknownAction,
        Outcome::PlaybackFailed,
    ];

    /// Short identifier used in redirect URLs.
    pub fn code(self) -> &'static str {
        match self {
            Outcome::Accepted => "ok",
            Outcome::SpeechRejected => "speech-rejected",
            Outcome::SpeechInProgress => "speech-busy",
            Outcome::InvalidVolume => "bad-volume",
            Outcome::UnknownTrack => "bad-track",
            Outcome::UnknownAction => "bad-action",
            Outcome::PlaybackFailed => "playback-failed",
        }
    }

    pub fn from_code(code: &str) -> Option<Outcome> {
        Outcome::ALL.into_iter().find(|o| o.code() == code)
    }

    pub fn message(self) -> &'static str {
        match self {
            Outcome::Accepted => "Command accepted",
            Outcome::SpeechRejected => "Busy or invalid message (1–300 characters)",
            Outcome::SpeechInProgress => "Speech in progress",
            Outcome::InvalidVolume => "Invalid volume",
            Outcome::UnknownTrack => "Unknown track",
            Outcome::UnknownAction => "Unknown action",
            Outcome::PlaybackFailed => "Could not play track",
        }
    }

    pub fn http_status(self) -> u16 {
        match self {
            Outcome::Accepted => 200,
            Outcome::SpeechRejected | Outcome::SpeechInProgress => 409,
            Outcome::InvalidVolume | Outcome::UnknownTrack | Outcome::UnknownAction => 400,
            Outcome::PlaybackFailed => 500,
        }
    }
}

/// Snapshot of the audio system for status displays.
pub struct Status {
    pub tracks: Vec<String>,
    pub track: Option<String>,
    pub speaking: bool,
    pub playing: bool,
    pub paused: bool,
    pub volume: f64,
}

struct State {
    music: Option<Player>,
    track: Option<String>,
    playing: bool,
    paused: bool,
    speaking: bool,
    volume: f64,
}

pub struct Audio {
    mixer: Mixer,
    music_dir: PathBuf,
    state: Mutex<State>,
}

impl Audio {
    pub fn new(mixer: Mixer, music_dir: PathBuf) -> Audio {
        Audio {
            mixer,
            music_dir,
            state: Mutex::new(State {
                music: None,
                track: None,
                playing: false,
                paused: false,
                speaking: false,
                volume: 0.5,
            }),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Audio files directly inside the music directory, sorted by name.
    pub fn tracks(&self) -> Vec<String> {
        let Ok(entries) = fs::read_dir(&self.music_dir) else {
            return Vec::new();
        };
        let mut tracks: Vec<String> = entries
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|name| {
                Path::new(name)
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| {
                        AUDIO_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str())
                    })
            })
            .collect();
        tracks.sort();
        tracks
    }

    pub fn status(&self) -> Status {
        let tracks = self.tracks();
        let s = self.lock();
        let busy = s.music.as_ref().is_some_and(|p| !p.empty());
        Status {
            tracks,
            track: s.track.clone(),
            speaking: s.speaking,
            playing: s.playing && (s.paused || s.speaking || busy),
            paused: s.paused,
            volume: s.volume,
        }
    }

    pub fn set_volume(&self, volume: f64) -> Outcome {
        if !(0.0..=1.0).contains(&volume) {
            return Outcome::InvalidVolume;
        }
        let mut s = self.lock();
        s.volume = volume;
        if let Some(player) = &s.music {
            player.set_volume(s.volume as f32);
        }
        Outcome::Accepted
    }

    pub fn play(&self, track: Option<&str>) -> Outcome {
        // Hold the lock across the directory scan and file open so the
        // speech check and the track change happen atomically.
        let mut s = self.lock();
        if s.speaking {
            return Outcome::SpeechInProgress;
        }
        let Some(track) = track.filter(|t| self.tracks().iter().any(|known| known == t)) else {
            return Outcome::UnknownTrack;
        };
        let decoder = match open_audio(&self.music_dir.join(track)) {
            Ok(decoder) => decoder,
            Err(e) => {
                eprintln!("Could not play {track}: {e}");
                return Outcome::PlaybackFailed;
            }
        };
        let player = Player::connect_new(&self.mixer);
        player.set_volume(s.volume as f32);
        player.append(decoder);
        // Replacing the old player drops it, which stops the previous track.
        s.music = Some(player);
        s.track = Some(track.to_owned());
        s.playing = true;
        s.paused = false;
        Outcome::Accepted
    }

    pub fn pause(&self) -> Outcome {
        let mut s = self.lock();
        if let Some(player) = &s.music {
            player.pause();
        }
        s.paused = true;
        Outcome::Accepted
    }

    pub fn resume(&self) -> Outcome {
        let mut s = self.lock();
        s.paused = false;
        if !s.speaking {
            if let Some(player) = &s.music {
                player.play();
            }
        }
        Outcome::Accepted
    }

    pub fn stop(&self) -> Outcome {
        let mut s = self.lock();
        s.music = None;
        s.track = None;
        s.playing = false;
        s.paused = false;
        Outcome::Accepted
    }

    /// Queue a text-to-speech message. Music pauses while it is spoken.
    pub fn speak(self: &Arc<Self>, text: &str) -> Outcome {
        if text.trim().is_empty() || text.chars().count() > MAX_SPEECH_CHARS {
            return Outcome::SpeechRejected;
        }
        let mut s = self.lock();
        if s.speaking {
            return Outcome::SpeechRejected;
        }
        let audio = Arc::clone(self);
        let text = text.to_owned();
        let spawned = thread::Builder::new()
            .name("speech".into())
            .spawn(move || audio.run_speech(&text));
        if let Err(e) = spawned {
            eprintln!("Speech failed: {e}");
            return Outcome::SpeechRejected;
        }
        s.speaking = true;
        if let Some(player) = &s.music {
            player.pause();
        }
        Outcome::Accepted
    }

    fn run_speech(&self, text: &str) {
        if let Err(e) = self.say(text) {
            eprintln!("Speech failed: {e}");
        }
        let mut s = self.lock();
        s.speaking = false;
        if s.playing && !s.paused {
            if let Some(player) = &s.music {
                player.play();
            }
        }
    }

    fn say(&self, text: &str) -> Result<(), Box<dyn Error>> {
        let dir = PrivateTempDir::create()?;
        let wav = dir.path().join("speech.wav");
        synthesize(text, &wav)?;
        let decoder = open_audio(&wav)?;
        let player = Player::connect_new(&self.mixer);
        player.set_volume(self.lock().volume as f32);
        player.append(decoder);
        player.sleep_until_end();
        Ok(())
    }
}

fn open_audio(path: &Path) -> Result<Decoder<BufReader<File>>, Box<dyn Error>> {
    Ok(Decoder::try_from(File::open(path)?)?)
}

/// Render `text` to a WAV file with espeak-ng.
fn synthesize(text: &str, wav: &Path) -> Result<(), Box<dyn Error>> {
    let mut child = Command::new("espeak-ng")
        .arg("-w")
        .arg(wav)
        .arg("--stdin")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .map_err(|e| format!("could not start espeak-ng: {e}"))?;
    let written = child
        .stdin
        .take()
        .map(|mut stdin| stdin.write_all(text.as_bytes()));
    let deadline = Instant::now() + ESPEAK_TIMEOUT;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err("espeak-ng timed out".into());
        }
        thread::sleep(Duration::from_millis(50));
    };
    if let Some(Err(e)) = written {
        return Err(format!("could not send text to espeak-ng: {e}").into());
    }
    if !status.success() {
        return Err(format!("espeak-ng exited with {status}").into());
    }
    Ok(())
}

/// A directory only this user can access, removed when dropped.
struct PrivateTempDir(PathBuf);

impl PrivateTempDir {
    fn create() -> std::io::Result<PrivateTempDir> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let base = std::env::temp_dir();
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        loop {
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = base.join(format!("robocar-speech-{}-{nanos}-{n}", std::process::id()));
            match DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => return Ok(PrivateTempDir(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for PrivateTempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
