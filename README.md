# Autonomous Robocar Sound System

A standalone audio system for an autonomous Robocar that allows users to play music, control volume, and send text-to-speech messages through a phone or computer.

The audio system does not control the motors or interfere with autonomous driving. ROS 2 and Podman are optional.

The server is written in Rust and runs on Linux (Raspberry Pi OS, Ubuntu, Debian). Windows is not supported.

## 1. Running on Raspberry Pi (Linux)

Open a terminal on the Raspberry Pi.

### Download the repository

```bash
git clone https://github.com/j2aguirre/Autonomous-Robocar-Sound.git
cd Autonomous-Robocar-Sound
```

If the repository is private, GitHub authentication is required.

### Install system dependencies

```bash
sudo apt update
sudo apt install -y build-essential pkg-config libasound2-dev espeak-ng curl
```

### Install Rust

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Accept the default installation, then load Rust into the current terminal:

```bash
source "$HOME/.cargo/env"
```

### Build the audio server

```bash
cargo build --release
```

The first build downloads the Rust libraries and can take several minutes on a Raspberry Pi. Later builds are much faster.

### Set the login password

```bash
export CAR_TOKEN='YourPrivatePassword'
```

Replace YourPrivatePassword with your desired password (at least 12 characters).

### Start the audio server

Run this from the repository folder, so the server finds the music/ folder:

```bash
./target/release/robocar-sound
```

### Find the Raspberry Pi IP address

Open another terminal and run:

```bash
hostname -I
```

### Connect using your phone

Open the following address in your phone's browser:

http://RASPBERRY_PI_IP:8000

Login credentials:
- Username: car
- Password: The password you set in the terminal.

The phone and Raspberry Pi must be connected to the same network.

A working speaker must be connected and configured on the Raspberry Pi.

## 2. Adding Music

Place MP3, WAV, or OGG audio files inside the music/ folder.

Tap "Refresh status" on the website if new songs do not appear.

To use a different folder, set `CAR_MUSIC_DIR` before starting the server:

```bash
export CAR_MUSIC_DIR=/path/to/music
```

Music files excluded by .gitignore must be transferred to the Raspberry Pi separately.

No music is included in the repository.

## 3. Audio Features

- Text-to-speech
- Quick phrases (Excuse me, Clear path, Thank you) that speak with one tap
- Music playback
- Pause and resume music
- Stop music
- Volume control
- Phone and computer compatibility
- Password-protected website
- Independent operation from autonomous driving

Music automatically pauses during text-to-speech and resumes afterward unless manually paused or stopped.

The website uses no JavaScript. Every button submits a form and the page reloads with the result. Tap "Refresh status" to see changes made from another device or by ROS 2.

## 4. Restarting the Server

Press Ctrl+C in the terminal to stop the server.

```bash
export CAR_TOKEN='YourPrivatePassword'
./target/release/robocar-sound
```

The dependencies only need to be installed during the initial setup. Run `cargo build --release` again after pulling new changes.

## 5. Optional ROS 2 Integration

The ROS 2 bridge is a build option. Build it in a terminal where ROS 2 is sourced:

```bash
source /opt/ros/$ROS_DISTRO/setup.bash
cargo build --release --features ros
```

Then start the server with the bridge enabled:

```bash
export ENABLE_ROS=1
./target/release/robocar-sound
```

Test text-to-speech from another sourced ROS 2 terminal:

```bash
ros2 topic pub --once /tts_request std_msgs/msg/String "{data: 'Hello from ROS'}"
```

The phone interface does not require ROS 2.

Automatic situation-based music is not currently implemented.

## 6. Optional Podman Setup

The server can also run in a container with [Podman](https://podman.io). Install it on the Raspberry Pi:

```bash
sudo apt install -y podman
```

The image is based on Rocky Linux 10 and is built for the CPU of the machine that builds it. On a Raspberry Pi this needs a 64-bit operating system, because Rocky Linux 10 has no 32-bit ARM images.

Build the image from the repository folder:

```bash
podman build -t robocar-sound .
```

Start the container:

```bash
export CAR_TOKEN='YourPrivatePassword'
podman run --rm --name robocar-sound -p 8000:8000 -e CAR_TOKEN --device /dev/snd --group-add keep-groups -v "$PWD/music:/app/music:ro,Z" robocar-sound
```

Press Ctrl+C to stop it.

- `--device /dev/snd` gives the container the speaker, and `--group-add keep-groups` keeps your `audio` group membership so rootless Podman may use it. If there is no sound, check that your user is in the `audio` group (`groups`).
- `-v "$PWD/music:/app/music:ro,Z"` shares the music/ folder with the container, read-only.

Stop the native server before starting the container, since both use port 8000.

The container is standalone and does not include ROS 2. Bluetooth and PipeWire audio may require additional configuration.

## 7. HTTP API

Scripts can control the car with the JSON API. Every request needs the login credentials, and POST requests also need the header `X-Car-Request: 1`.

```bash
curl -u car:YourPrivatePassword http://RASPBERRY_PI_IP:8000/api/status
```

```bash
curl -u car:YourPrivatePassword -H 'X-Car-Request: 1' -H 'Content-Type: application/json' -d '{"text":"Hello"}' http://RASPBERRY_PI_IP:8000/api/speak
```

```bash
curl -u car:YourPrivatePassword -H 'X-Car-Request: 1' -H 'Content-Type: application/json' -d '{"action":"play","track":"song.mp3"}' http://RASPBERRY_PI_IP:8000/api/music
```

`/api/music` actions are `play` (with `track`), `pause`, `resume`, `stop`, and `volume` (with `value` from 0 to 1).

## 8. Updating the Repository

After making and testing changes locally:

```bash
cargo test
git add .
git commit -m "Updated audio system"
git push
```

To download the latest changes:

```bash
git pull origin main
```

## 9. Security

- Only use the website on trusted private networks.
- Do not forward port 8000 to the public internet.
- HTTP communication is not encrypted.
- Do not upload passwords to GitHub.
- Only allow trusted ROS 2 publishers.
