# A GPU server for Figaro (optional)

The program works without it. If you have a machine with an NVIDIA GPU, it can add two things:

- **livelier voices** for the spoken replies (Supertonic, Qwen3-TTS) instead of the system's;
- **finding a button on the screenshot** when the window's list of controls has none with that name.

There is no shared server and no default address: you run your own, then enter its address and token in the program. The app (macOS or Windows) reaches it over the internet through one entrance.

```
Figaro (Mac / Windows)
   │  https://DOMAIN  and  wss://DOMAIN/v1/realtime      the device's token
   ▼
proxy with a certificate (Coolify's Traefik, or Caddy)
   ▼
gateway: tokens, limits, log (who and how much, never the content)
   ▼  private network `models`: no open ports, no way out
holo (where to click)   whisper (speech → text)   voice (text → speech, optional)
```

The models, their Hugging Face links and how much memory they need: [models.md](models.md).

## Set it up

On a server with NVIDIA, Docker and the NVIDIA Container Toolkit:

```sh
git clone <this repository> && cd figaro/server
cp .env.example .env        # DOMAIN and the rest
scripts/deploy.sh traefik   # Traefik is already there (Coolify); caddy: a bare server; none: 127.0.0.1 only
```

`deploy.sh` downloads the weights (`scripts/fetch-models.sh`, that is, the `fetch` service in `compose.yaml`), builds the gateway, starts everything and waits for the models to load (a few minutes the first time). The voices are off until you turn them on in `.env`: see "Spoken replies" in [models.md](models.md).

The domain must point at the server. The proxy gets the certificate. WebSocket works behind Cloudflare in proxy mode; the request body limit there is 100 MB.

## Connect the program

1. Make a token for this computer (next section).
2. In Figaro open the page “Spoken answers” → “Your own Figaro server”. Enter the address, for example `https://gpu.example.com`, and the token.
3. Press “Check”, then choose the voice under “Voice of the answers”. Everything is kept at once.

Or set `FIGARO_GPU_URL` and `FIGARO_GPU_TOKEN`: they win over the settings. Without both an address and a token the system's voice speaks and no screenshot goes to a server.

## Tokens

Each computer has its own. The server keeps only its SHA-256; the token itself is shown once.

```sh
docker compose exec gateway gateway token add macbook    # prints sdk_…
docker compose exec gateway gateway token list
docker compose exec gateway gateway token revoke macbook # at once, with its sessions and sockets
```

Neither the program nor the repository contains a token.

Without a token the gateway answers 401 and nothing reaches the models. One token may make up to `GATEWAY_PER_MINUTE` requests a minute (429 beyond that). A request body is at most 25 MB.

## Protocol

`Authorization: Bearer <token>` everywhere.

| Request | What it does |
|---|---|
| `GET /health` | No token: `{"ok":true,"holo":true,"whisper":true}` |
| `POST /v1/session` | Device token → `{"token":"sds_…","expires_in":600}` for 10 minutes (for a browser and anything else that should not keep the device token) |
| `POST /v1/ground` | `{"image":"<base64 PNG/JPEG or data URL>","target":"the = button"}` → `{"x","y","nx","ny","width","height","ms"}`: the point in the frame's pixels and as fractions 0..1 |
| `POST /v1/transcribe?language=en` | Body: WAV → `{"text","ms"}` |
| `POST /v1/audio/speech` | Speech, as in OpenAI's API: `{"model":"supertonic"\|"qwen-tts","input":"Done.","voice":"F1","language":"en"}` → WAV; synthesis time in the `X-Synthesis-Ms` header. Only when `voice` is running (`models.md`) |
| `GET /v1/voices` | The voices and languages of the running engines |
| `POST /v1/chat/completions` | OpenAI-compatible, model `holo` |
| `POST /v1/audio/transcriptions` | OpenAI-compatible (multipart), model `whisper` |
| `GET /v1/models` | The list of models |
| `GET /v1/realtime` | WebSocket, see below |

### `/v1/realtime`

One connection per work session. The token goes in the header; a browser, which cannot set that header, passes a session token: `?token=sds_…`. Events are JSON in text messages; `id` comes back in the answer.

From the client:

- `{"type":"audio.append","audio":"<base64 PCM 16-bit mono>","rate":16000}`: a piece of speech while the key is held; no answer. Up to 2 minutes.
- `{"type":"audio.commit","language":"en","id":1}` → `{"type":"transcript","text":"…","ms":…,"id":1}`.
- `{"type":"audio.clear"}`: forget the collected speech.
- `{"type":"ground","image":"…","target":"…","id":2}` → `{"type":"point","x":…,"y":…,…,"id":2}`.
- `{"type":"ping"}` → `{"type":"pong"}`.

An error is `{"type":"error","message":"…","id":…}`, and the connection stays open. A revoked token closes the connection.

## Check it

```sh
curl -s https://DOMAIN/health
curl -s -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
  -d "{\"image\":\"$(base64 -w0 shot.png)\",\"target\":\"the close button\"}" https://DOMAIN/v1/ground
curl -s -H "Authorization: Bearer $TOKEN" --data-binary @phrase.wav 'https://DOMAIN/v1/transcribe?language=en'
curl -s -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
  -d '{"model":"supertonic","input":"Done: the calculator shows one thousand.","voice":"F1","language":"en"}' \
  https://DOMAIN/v1/audio/speech -o reply.wav
```

The gateway is in `gateway/` (Rust, axum). To build and test it without Docker: `cd gateway && cargo test --release`.
