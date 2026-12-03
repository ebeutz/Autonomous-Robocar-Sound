//! Robocar audio server: music playback and text-to-speech controlled from a phone.

mod audio;
#[cfg(feature = "ros")]
mod ros;
mod web;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use audio::Audio;

const LISTEN_ADDR: &str = "0.0.0.0:8000";
const MIN_TOKEN_CHARS: usize = 12;
const WORKER_THREADS: usize = 4;

fn main() -> ExitCode {
    let token = std::env::var("CAR_TOKEN").unwrap_or_default();
    if token.chars().count() < MIN_TOKEN_CHARS {
        eprintln!("Set CAR_TOKEN to at least {MIN_TOKEN_CHARS} characters");
        return ExitCode::FAILURE;
    }

    let music_dir =
        PathBuf::from(std::env::var_os("CAR_MUSIC_DIR").unwrap_or_else(|| "music".into()));
    if let Err(e) = std::fs::create_dir_all(&music_dir) {
        eprintln!("Could not create music folder {}: {e}", music_dir.display());
        return ExitCode::FAILURE;
    }

    // The output stream must stay alive for as long as audio should play.
    let mut output = match rodio::DeviceSinkBuilder::open_default_sink() {
        Ok(output) => output,
        Err(e) => {
            eprintln!("Could not open the default audio output: {e}");
            return ExitCode::FAILURE;
        }
    };
    output.log_on_drop(false);
    let audio = Arc::new(Audio::new(output.mixer().clone(), music_dir));

    if std::env::var("ENABLE_ROS").as_deref() == Ok("1") {
        #[cfg(feature = "ros")]
        ros::spawn(Arc::clone(&audio));
        #[cfg(not(feature = "ros"))]
        eprintln!(
            "ENABLE_ROS=1 ignored: rebuild with `cargo build --release --features ros` in a sourced ROS 2 environment"
        );
    }

    println!("Robocar audio listening on http://{LISTEN_ADDR}");
    if let Err(e) = web::serve(audio, token, LISTEN_ADDR, WORKER_THREADS) {
        eprintln!("Server error: {e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
