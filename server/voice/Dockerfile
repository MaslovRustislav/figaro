# Voice replies: Supertonic-3 (CPU, 31 languages) and Qwen3-TTS (GPU, 10 languages).
# The vLLM image brings a PyTorch built for current NVIDIA cards.
ARG VLLM_IMAGE=vllm/vllm-openai:v0.35.0
FROM ${VLLM_IMAGE}
RUN pip install --no-cache-dir qwen-tts==0.1.1 supertonic==1.3.1 soundfile
COPY server.py /app/server.py
ENTRYPOINT ["python3", "/app/server.py"]
