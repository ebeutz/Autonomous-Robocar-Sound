import os, secrets, threading, subprocess, tempfile
from pathlib import Path
from flask import Flask, request, jsonify, send_from_directory
from werkzeug.exceptions import Unauthorized
import pygame
app=Flask(__name__)
TOKEN=os.environ.get('CAR_TOKEN','')
if len(TOKEN)<12: raise RuntimeError('Set CAR_TOKEN to at least 12 characters')
ROOT=Path(__file__).parent
MUSIC=ROOT/'music'; MUSIC.mkdir(exist_ok=True)
pygame.mixer.init()
lock=threading.RLock(); speaking=False; playing=False; paused=False; volume=.5
pygame.mixer.music.set_volume(volume)
def tracks(): return sorted(p.name for p in MUSIC.iterdir() if p.is_file() and p.suffix.lower() in {'.mp3','.wav','.ogg'})
@app.before_request
def auth():
    a=request.authorization
    if not a or a.username!='car' or not secrets.compare_digest(a.password or '',TOKEN):
        return ('Authentication required',401,{'WWW-Authenticate':'Basic realm="Car audio"'})
    if request.method=='POST' and request.headers.get('X-Car-Request')!='1': return ('Forbidden',403)
@app.get('/')
def index(): return send_from_directory(ROOT,'index.html')
@app.get('/api/status')
def status():
    with lock: return jsonify(tracks=tracks(),speaking=speaking,volume=volume,playing=playing and (paused or speaking or pygame.mixer.music.get_busy()),paused=paused)
def speak(text):
    global speaking
    try:
        with tempfile.TemporaryDirectory() as d:
            f=str(Path(d)/'speech.wav')
            if os.name == 'nt':
                script = "Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.SetOutputToWaveFile($env:CAR_WAV); try { $s.Speak($env:CAR_TEXT) } finally { $s.Dispose() }"
                subprocess.run(['powershell.exe','-NoProfile','-NonInteractive','-Command',script], env={**os.environ,'CAR_WAV':f,'CAR_TEXT':text},check=True,timeout=45)
            else:
                subprocess.run(['espeak-ng','-w',f,'--stdin'],input=text,text=True,check=True,timeout=15)
            with lock:
                sound=pygame.mixer.Sound(f); sound.set_volume(volume); channel=sound.play()
            if channel:
                while channel.get_busy(): threading.Event().wait(.05)
    except Exception: app.logger.exception('Speech failed')
    finally:
        with lock:
            speaking=False
            if playing and not paused: pygame.mixer.music.unpause()
def enqueue(text):
    global speaking
    if not isinstance(text,str) or not text.strip() or len(text)>300: return False
    with lock:
        if speaking: return False
        speaking=True; pygame.mixer.music.pause()
        threading.Thread(target=speak,args=(text,),daemon=True).start(); return True
@app.post('/api/speak')
def speech():
    if not enqueue((request.get_json(silent=True) or {}).get('text')): return jsonify(error='Busy or invalid message (1–300 characters)'),409
    return jsonify(ok=True)
@app.post('/api/music')
def music():
    global playing,paused,volume
    data=request.get_json(silent=True) or {}; action=data.get('action')
    with lock:
        if action=='volume':
            try: v=float(data['value']); assert 0<=v<=1
            except (ValueError,TypeError,KeyError,AssertionError): return jsonify(error='Invalid volume'),400
            volume=v; pygame.mixer.music.set_volume(v)
        elif action=='play':
            if speaking: return jsonify(error='Speech in progress'),409
            if data.get('track') not in tracks(): return jsonify(error='Unknown track'),400
            pygame.mixer.music.load(str(MUSIC/data['track'])); pygame.mixer.music.play(); playing=True; paused=False
        elif action=='pause': pygame.mixer.music.pause(); paused=True
        elif action=='resume':
            paused=False
            if not speaking: pygame.mixer.music.unpause()
        elif action=='stop': pygame.mixer.music.stop(); playing=False; paused=False
        else: return jsonify(error='Unknown action'),400
    return jsonify(ok=True)
def ros_bridge():
    import rclpy
    from std_msgs.msg import String
    rclpy.init(); node=rclpy.create_node('phone_audio')
    node.create_subscription(String,'/tts_request',lambda msg: enqueue(msg.data),10)
    try: rclpy.spin(node)
    finally: node.destroy_node(); rclpy.shutdown()
if __name__=='__main__':
    if os.getenv('ENABLE_ROS')=='1': threading.Thread(target=ros_bridge,daemon=True).start()
    app.run(host='0.0.0.0',port=8000,threaded=True)
