# Mediciones en el equipo de desarrollo

Equipo: AMD Ryzen 3 3250U (2 núcleos / 4 hilos), 9.6 GiB de RAM, sin GPU usable para IA.

## LLM (Ollama 0.40.13, solo CPU)

| Modelo | Tiempo por respuesta (~90–110 tokens) | Velocidad | RAM del proceso |
|---|---|---|---|
| `qwen3.5:2b-q4_K_M` | ~45 s | ~3.3 tok/s | ~2.1 GB |
| `qwen3.5:4b-q4_K_M` | ~72 s | ~2.4–2.9 tok/s | ~4.0 GB |

## Compilación del plugin

| Acción | Tiempo |
|---|---|
| Primera compilación de `musa-plugin` (release, con dependencias) | 2 min 05 s |
| Empaquetado e instalación (`scripts/instalar-plugin.sh`, xtask incluido) | 39 s |
| Recompilación tras modificar `musa-plugin/src/lib.rs` | 8 s |

## FastSD CPU (OpenVINO 2026.2, PyTorch 2.8 CPU)

Arranque: `env/bin/python src/app.py --api` desde `~/Proyectos/fastsdcpu`; listo en ~20 s en
`http://localhost:8000`. Documentación en `/api/docs`, esquema en `/api/openapi.json`.

Petición: `POST /api/generate` con JSON
`{"prompt", "use_openvino": true, "openvino_lcm_model_id": "rupeshs/sdxs-512-0.9-openvino",
"use_tiny_auto_encoder": true, "inference_steps": 1, "image_width": 512, "image_height": 512,
"use_seed": true, "seed"}`.
Respuesta: `{"latency": float, "images": [base64 JPEG], "error": str}`.

| Modelo | Primera imagen (incluye descarga y compilación) | Siguientes | RAM liberada del sistema |
|---|---|---|---|
| SDXS-512 OpenVINO, 1 paso, TAESD | 151 s | 12–14 s | ~2.6 GB (RSS del proceso 5.8 GB, parte es memoria mapeada de archivos) |

## Qwen3-TTS 0.6B CustomVoice (CPU, float32, paquete `qwen-tts`)

Entorno propio en `~/Proyectos/qwen-tts/env` (PyTorch CPU); modelo en
`~/Proyectos/qwen-tts/modelos/Qwen3-TTS-12Hz-0.6B-CustomVoice` (2.4 GB).

| Frase | Audio | Tiempo total (carga + síntesis) | RAM máxima |
|---|---|---|---|
| "Tu preset Canto de las Estrellas está listo" (voz Serena, español) | 3.4 s a 24 kHz | 101 s | 5.4 GB |

## Pocket TTS (Kyutai) — motor de voz elegido

`pocket-tts` 4.0.1 en el mismo entorno de PyTorch CPU. Voz integrada "lola" (`--language spanish`).

| Modelo | Tiempo (ya descargado) | RAM máxima | Descarga |
|---|---|---|---|
| `spanish` | 9.5 s | 1.0 GB | ~200 MB |
| `spanish_24l` | 17.7 s | 2.4 GB | ~600 MB |

Qwen3-TTS se descartó: sin voces nativas en español (acento marcado), 101 s y 5.4 GB por aviso.
