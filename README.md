
# Autonomous Robocar Sound System

A standalone audio system for an autonomous Robocar that allows users to play music, control volume, and send text-to-speech messages through a phone or computer.

The audio system does not control the motors or interfere with autonomous driving. ROS 2 and Docker are optional.

## 1. Testing on Windows (VS Code)

Open the project folder in VS Code and open a PowerShell terminal.

### Create a Python virtual environment

```powershell
py -m venv .venv
```

### Install the required libraries

```powershell
.\.venv\Scripts\python.exe -m pip install flask pygame
```

### Set the login password

```powershell
$env:CAR_TOKEN="YourPrivatePassword"
```

Replace YourPrivatePassword with your desired password.

### Start the audio server

```powershell
.\.venv\Scripts\python.exe app.py
```

### Open the website on your computer

Open the following address in your browser:

http://localhost:8000

Login credentials:
- Username: car
- Password: The password you set in the terminal.

### Connect using your phone

Open another terminal and run:

```powershell
ipconfig
```

Find your Wi-Fi IPv4 address.

On your phone, open:

http://YOUR_IPV4_ADDRESS:8000

Both devices must be connected to the same Wi-Fi network.

## 2. Running on Raspberry Pi (Linux)

Open a terminal on the Raspberry Pi.

### Download the repository

```bash
git clone https://github.com/j2aguirre/Autonomous-Robocar-Sound.git
cd Autonomous-Robocar-Sound
```

If the repository is private, GitHub authentication is required.

### Update and install dependencies

```bash
sudo apt update
sudo apt install -y python3-venv espeak-ng python3-pygame
```

### Create a Python virtual environment

```bash
python3 -m venv --system-site-packages .venv
```

### Activate the virtual environment

```bash
source .venv/bin/activate
```

### Install the required libraries

```bash
pip install -r requirements.txt
```

### Set the login password

```bash
export CAR_TOKEN='YourPrivatePassword'
```

### Start the audio server

```bash
python app.py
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

## 3. Adding Music

Place MP3, WAV, or OGG audio files inside the music/ folder.

Refresh the website or restart the server if the new songs do not appear.

Music files excluded by .gitignore must be transferred to the Raspberry Pi separately.

No music is included in the repository.

## 4. Audio Features

- Text-to-speech
- Music playback
- Pause and resume music
- Stop music
- Volume control
- Phone and computer compatibility
- Password-protected website
- Independent operation from autonomous driving

Music automatically pauses during text-to-speech and resumes afterward unless manually paused or stopped.

## 5. Restarting the Server

Press Ctrl+C in the terminal to stop the server.

Windows:

```powershell
$env:CAR_TOKEN="YourPrivatePassword"
.\.venv\Scripts\python.exe app.py
```

Raspberry Pi:

```bash
source .venv/bin/activate
export CAR_TOKEN='YourPrivatePassword'
python app.py
```

The dependencies only need to be installed during the initial setup.

## 6. Optional ROS 2 Integration

Run the application in a sourced ROS 2 environment with rclpy and std_msgs available.

```bash
export ENABLE_ROS=1
python app.py
```

Test text-to-speech from another sourced ROS 2 terminal:

```bash
ros2 topic pub --once /tts_request std_msgs/msg/String "{data: 'Hello from ROS'}"
```

The phone interface does not require ROS 2.

Automatic situation-based music is not currently implemented.

## 7. Optional Docker Setup

For Linux hosts with working ALSA audio:

```bash
export CAR_TOKEN='YourPrivatePassword'
docker compose up --build
```

Stop the native Python server before starting Docker.

The current Docker configuration is standalone and does not include ROS 2. Bluetooth and PipeWire audio may require additional configuration.

## 8. Updating the Repository

After making and testing changes locally:

```bash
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
