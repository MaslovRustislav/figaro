"""Speech for Figaro replies, OpenAI-style: POST /v1/audio/speech -> WAV.

Engines (VOICE_ENGINES, comma separated):
  supertonic  Supertonic-3, ONNX on the CPU, 31 languages, preset voices M1..M5, F1..F5
  qwen-tts    Qwen3-TTS CustomVoice on the GPU, 10 languages, preset speakers
Weights come from the Hugging Face cache filled by the `fetch` service; no internet here.
"""
import io, json, os, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import numpy as np
import soundfile as sf
from huggingface_hub import snapshot_download

ENGINES = [e.strip() for e in os.environ.get("VOICE_ENGINES", "supertonic,qwen-tts").split(",") if e.strip()]
QWEN_REPO = os.environ.get("QWEN_TTS_REPO", "Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice")
QWEN_REV = os.environ.get("QWEN_TTS_REVISION", "0c0e3051f131929182e2c023b9537f8b1c68adfe")
ST_REPO = os.environ.get("SUPERTONIC_REPO", "Supertone/supertonic-3")
ST_REV = os.environ.get("SUPERTONIC_REVISION", "724fb5abbf5502583fb520898d45929e62f02c0b")
MAX_CHARS = 1000
# Qwen3-TTS takes language names
QWEN_LANG = {"ru": "Russian", "en": "English", "zh": "Chinese", "ja": "Japanese", "ko": "Korean", "de": "German",
             "fr": "French", "pt": "Portuguese", "es": "Spanish", "it": "Italian"}

engines = {}


def load():
    if "supertonic" in ENGINES:
        from supertonic import TTS
        path = snapshot_download(ST_REPO, revision=ST_REV, local_files_only=True)
        tts = TTS(model_dir=path, auto_download=False)
        engines["supertonic"] = {"tts": tts, "lock": threading.Lock(), "styles": {}}
        print("supertonic ready", flush=True)
    if "qwen-tts" in ENGINES:
        import torch
        from qwen_tts import Qwen3TTSModel
        path = snapshot_download(QWEN_REPO, revision=QWEN_REV, local_files_only=True)
        m = Qwen3TTSModel.from_pretrained(path, device_map="cuda:0", dtype=torch.bfloat16)
        m.generate_custom_voice(text="Ready.", language="English", speaker="Ryan")  # warm the GPU
        engines["qwen-tts"] = {"tts": m, "lock": threading.Lock()}
        print("qwen-tts ready", flush=True)


def speak(model, text, voice, lang, speed):
    e = engines.get(model)
    if e is None:
        raise ValueError(f"engine {model!r} is not running here; running: {sorted(engines)}")
    with e["lock"]:
        if model == "supertonic":
            v = voice or "F1"
            style = e["styles"].get(v) or e["styles"].setdefault(v, e["tts"].get_voice_style(voice_name=v))
            kw = {"speed": speed} if speed else {}
            wav, _ = e["tts"].synthesize(text, voice_style=style, lang=lang or "en", **kw)
            return np.asarray(wav, dtype=np.float32).reshape(-1), e["tts"].sample_rate
        name = QWEN_LANG.get((lang or "").lower(), lang or "Auto")
        wavs, sr = e["tts"].generate_custom_voice(text=text, language=name, speaker=voice or "Ryan")
        return np.asarray(wavs[0], dtype=np.float32).reshape(-1), sr


class H(BaseHTTPRequestHandler):
    def reply(self, code, body, ctype="application/json"):
        if isinstance(body, (dict, list)):
            body = json.dumps(body, ensure_ascii=False).encode()
        self.send_response(code)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        if self.path == "/health":
            return self.reply(200, {"ok": bool(engines), "engines": sorted(engines)})
        if self.path == "/v1/voices":
            return self.reply(200, {
                "supertonic": {"voices": ["M1", "M2", "M3", "M4", "M5", "F1", "F2", "F3", "F4", "F5"], "languages": "31, e.g. ru en ro de fr es it pt pl uk"} if "supertonic" in engines else None,
                "qwen-tts": {"voices": engines["qwen-tts"]["tts"].get_supported_speakers() if "qwen-tts" in engines else [], "languages": sorted(QWEN_LANG)} if "qwen-tts" in engines else None,
            })
        self.reply(404, {"error": "not found"})

    def do_POST(self):
        if self.path != "/v1/audio/speech":
            return self.reply(404, {"error": "not found"})
        try:
            n = int(self.headers.get("Content-Length", "0"))
            req = json.loads(self.rfile.read(n) or b"{}")
            text = (req.get("input") or "").strip()
            if not text or len(text) > MAX_CHARS:
                return self.reply(400, {"error": f"input: 1..{MAX_CHARS} characters"})
            t0 = time.time()
            wav, sr = speak(req.get("model") or ENGINES[0], text, req.get("voice"), req.get("language"), req.get("speed"))
            buf = io.BytesIO()
            sf.write(buf, wav, sr, format="WAV", subtype="PCM_16")
            body = buf.getvalue()
            self.send_response(200)
            self.send_header("Content-Type", "audio/wav")
            self.send_header("Content-Length", str(len(body)))
            self.send_header("X-Synthesis-Ms", str(int((time.time() - t0) * 1000)))
            self.end_headers()
            self.wfile.write(body)
        except ValueError as e:
            self.reply(400, {"error": str(e)})
        except Exception as e:  # the message only, never the text that was asked for
            self.reply(500, {"error": type(e).__name__ + ": " + str(e)[:300]})

    def log_message(self, fmt, *args):  # no request lines with content
        pass


if __name__ == "__main__":
    load()
    ThreadingHTTPServer(("0.0.0.0", 8000), H).serve_forever()
