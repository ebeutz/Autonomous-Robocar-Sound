# Robocar phone audio
Standalone Linux/Raspberry Pi app. No motor commands. Requires a working ALSA speaker. On Pi:

```bash
sudo apt update
sudo apt install -y python3-venv espeak-ng python3-pygame
python3 -m venv --system-site-packages .venv
source .venv/bin/activate
pip install -r requirements.txt
export CAR_TOKEN='replace-with-a-long-private-password'
python app.py
```
Use `hostname -I` and open http://PI_IP:8000 on a phone on the same Wi-Fi. Login username `car`, password CAR_TOKEN. Use only a trusted private network: HTTP is not encrypted; do not forward port 8000. Put MP3/WAV/OGG files in music/. Volume changes apply to music and future speech. Speech pauses music and resumes it unless manually paused/stopped. Concurrent speech is rejected. No music included.

Optional ROS 2: run in a sourced ROS environment with rclpy and std_msgs available, and set ENABLE_ROS=1 before starting. Test with `ros2 topic pub --once /tts_request std_msgs/msg/String "{data: 'Hello from ROS'}"`. ROS publishers must be trusted. The app does not require ROS for phone use. Automatic situation music and hardware-specific audio configuration are not included.

Docker alternative (Linux host with ALSA): `export CAR_TOKEN=...` then `docker compose up --build`. Stop the native app first. For Bluetooth/PipeWire audio use native setup or configure audio forwarding separately. Docker variant is standalone, not ROS-enabled.
