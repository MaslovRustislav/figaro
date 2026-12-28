# Models

The weights are not in the repository. `scripts/fetch-models.sh` downloads them from Hugging Face into `HF_CACHE` once; after that the model servers work without the internet. The versions are pinned in `compose.yaml` (`*_REVISION`) and can be changed in `.env`.

| Service | Model | What for | GPU memory | Licence |
|---|---|---|---|---|
| `holo` | [Hcompany/Holo-3.1-9B](https://huggingface.co/Hcompany/Holo-3.1-9B) | Where to click: gives a point from a frame and a description of the target | ~21 GB (`HOLO_GPU_SHARE=0.7` of 32 GB) | Apache-2.0 |
| `whisper` | [openai/whisper-large-v3-turbo](https://huggingface.co/openai/whisper-large-v3-turbo) | Speech → text | ~4 GB (`WHISPER_GPU_SHARE=0.12`) | MIT |

Both run on [vLLM](https://docs.vllm.ai) (image `vllm/vllm-openai:v0.35.0`), with an OpenAI-compatible API inside the private network `models`.

### Spoken replies (optional: `COMPOSE_PROFILES=voice`)

| Service | Model | What for | Where | Licence |
|---|---|---|---|---|
| `voice` | [Supertone/supertonic-3](https://huggingface.co/Supertone/supertonic-3) | Speaks the replies: 31 languages (ru, en, ro, …), voices M1–M5, F1–F5 | CPU, ~0.4 GB | OpenRAIL-M (terms of use) |
| `voice` | [Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice](https://huggingface.co/Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice) | Speaks the replies, 10 languages (ru, en, …), preset voices | GPU, ~4 GB | Apache-2.0 |

The voices' weights join the download through `EXTRA_MODELS` in `.env`:

```
COMPOSE_PROFILES=voice
EXTRA_MODELS=Supertone/supertonic-3@724fb5abbf5502583fb520898d45929e62f02c0b Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice@0c0e3051f131929182e2c023b9537f8b1c68adfe
```

To run one of the two engines: `VOICE_ENGINES=supertonic` (no GPU) or `VOICE_ENGINES=qwen-tts`.

## Other models

Any model that vLLM supports is added the same way as `holo`: one more service in `compose.yaml` with `--served-model-name`, its `repo@rev` in `EXTRA_MODELS`, and its address in the gateway.

## What you need

- NVIDIA with 32 GB (checked on an RTX 5090) for both models together. With 24 GB: `HOLO_GPU_SHARE=0.8`, `WHISPER_GPU_SHARE=0.15` and `--max-model-len=8192` for Holo (not checked).
- Disk: ~25 GB for the weights.
- NVIDIA driver ≥ 570, Docker with the [NVIDIA Container Toolkit](https://docs.nvidia.com/datacenter/cloud-native/container-toolkit/latest/install-guide.html).

## Measurements (RTX 5090)

| What | Time |
|---|---|
| Holo, one point on a 1280×720 frame | model 0.2 s; from a client over the internet 0.4 s by WebSocket, 0.8–1.3 s by HTTP; off by 1–10 px |
| Supertonic-3, a phrase of 3–5 s (CPU, 32 cores) | 0.9–1.5 s; Whisper understood 17 of 17 phrases (ru, en, ro) |
| Qwen3-TTS 1.7B, a phrase of 3–5 s | 1.9–2.8 s, 4 GB of GPU; 5 of 5 |
| Whisper large-v3-turbo, a phrase of ~5 s | model 45–90 ms; from a client 0.08 s after the key is released by WebSocket, 0.2 s by HTTP (whisper small on the client's CPU: ~2.5 min) |
