<div align="center">

# 🎬 ViralCut2

**Локальная студия нарезки вертикальных клипов (TikTok · Reels · YouTube Shorts) из длинных видео — без облака, без подписок и без ограничений.**

[![Release](https://img.shields.io/github/v/release/vanwild11/ViralCut2?style=for-the-badge&color=6366f1&label=Release)](https://github.com/vanwild11/ViralCut2/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/vanwild11/ViralCut2/ci.yml?style=for-the-badge&label=CI)](https://github.com/vanwild11/ViralCut2/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-22c55e?style=for-the-badge)](LICENSE)
[![Platforms](https://img.shields.io/badge/OS-Windows%20x64%20%7C%20macOS%20Intel%20%7C%20Apple%20Silicon-0ea5e9?style=for-the-badge)](https://github.com/vanwild11/ViralCut2/releases)

[⬇️ Скачать v1.0.1](https://github.com/vanwild11/ViralCut2/releases/latest) · [✨ Возможности](#-возможности) · [⚡ GPU и платформы](#-поддержка-gpu-и-платформ) · [🛠 Сборка из исходников](#-сборка-из-исходников)

</div>

---

## 🚀 Что такое ViralCut2

**ViralCut2** превращает длинные подкасты, стримы, интервью и YouTube-видео в готовые вертикальные ролики прямо на вашем компьютере. Вся обработка — поиск моментов, распознавание речи (Whisper), наложение субтитров, трекинг лица и рендер — происходит **100% локально**.

```text
  Видео / YouTube URL ──▶ Умный поиск моментов ──▶ Редактор (формат, субтитры, музыка, баннер) ──▶ GPU-экспорт пачкой
```

---

## ✨ Возможности

| Категория | Что умеет ViralCut2 |
| :--- | :--- |
| 🎯 **Поиск моментов** | Автоматический анализ аудио и речи, пресеты длительности, точная подстройка границ на таймлайне и ручное добавление клипов |
| 📐 **Форматы и композиции** | `9:16`, `4:5`, `1:1`, `4:3`, `16:9`, `21:9`, `3:4`, `2:3` · режимы **Clean**, **Blur**, **Split 50/50** (второе видео / B-roll) и **PiP** |
| 💬 **Локальные субтитры** | Встроенный офлайн-движок **Whisper (`whisper.cpp`)** — распознавание речи, редактирование таймингов и стилей без API-ключей |
| 🎵 **Звук и монтаж** | Фоновая музыка с автоприглушением речи (**ducking**), нормализация громкости под **−14 LUFS**, ускорение (`0.8×–1.5×`) и обрезка пауз |
| 🖼 **Брендинг** | Наложение логотипа/баннера, хук-титр в начале клипа, генерация обложек и именование файлов |
| 🎛 **Контроль нагрузки** | Регулятор лимита CPU (`20%–100%`), мониторинг CPU/RAM/GPU/диска в реальном времени и встроенный бенчмарк энкодеров |

---

### Новое: функции, перенесённые из boCut

| Функция | Где в приложении | Что делает |
| :--- | :--- | :--- |
| 🎥 **Вебка + Экран** | Композиция → «Вебка + Экран» | Автопоиск рамки вебки по кадрам (YuNet + поиск рамки), ручное выделение мышью, быстрые углы, пресеты стримеров, высота зоны, вебка сверху/снизу, разделитель, режим «вебка + залипалка» |
| 🙂 **Умный кроп по лицам** | Кадр → авто-кроп | YuNet теперь работает и на Windows (чистый Rust, без OpenCV/DLL), слежение за говорящим по движению рта |
| 🍿 **Фулл + залипалка** | Композиция → «Фулл + залипалка» | Кадр целиком сверху на размытом фоне, второе видео снизу (35–65 %) |
| 📢 **Баннер с озвучкой** | Баннер → «Баннер с озвучкой» | PNG/GIF/WEBM/MP4, хромакей (зелёный/чёрный), одна вставка в самую длинную паузу речи, приглушение основного звука |
| 🚀 **Автопостинг Zernio** | Экспорт → «Автопостинг», ключ — в Настройках | Instagram Reels, TikTok, YouTube Shorts: сейчас, по расписанию или пачкой с интервалом |
| 🤖 **Автопилот** | Источник → «Автопилот» | Следит за каналами YouTube и Twitch и сам режет каждое новое видео с настройками последнего ручного экспорта; лента готовых нарезок |

---

## ⚡ Поддержка GPU и платформ

ViralCut2 автоматически тестирует доступные видеокарты при первом запуске и выбирает самый быстрый рабочий энкодер с гарантированным откатом на CPU при любых проблемах драйвера.

| Платформа | Установщик | Аппаратный рендер видео (H.264) | Субтитры (Whisper) |
| :--- | :--- | :--- | :--- |
| **Windows x64** | `.exe` (NSIS) · `.msi` | **NVIDIA NVENC** · **AMD AMF** · **Intel QuickSync** · **Vulkan Video** · **MediaFoundation** · fallback **CPU (`libx264`)** | **Vulkan GPU** (NVIDIA / AMD / Intel) + авто-fallback **CPU** |
| **macOS Intel (`x86_64`)** | `.dmg` · `.app` | **Apple VideoToolbox** + **CPU (`libx264`)** | Нативный `x86_64` CPU |
| **macOS Apple Silicon (`arm64`)** | `.dmg` · `.app` | **Apple VideoToolbox** + **CPU (`libx264`)** | **Apple Metal GPU** + CPU |

> **Модели Whisper:** в установщик встроена сбалансированная модель `ggml-small-q5_1.bin`. Также поддерживаются `tiny`, `base`, `small`, `medium` и `large-v3-turbo` (достаточно поместить файл в папку `models/` или указать путь через `VIRALCUT2_WHISPER_MODEL`).

---

## ⬇️ Установка

1. Перейдите на страницу **[Releases](https://github.com/vanwild11/ViralCut2/releases/latest)**.
2. Скачайте установщик под вашу систему:
   * **Windows 10 / 11 (64-bit):** `ViralCut2_1.0.1_x64-setup.exe` или `.msi`
   * **macOS Intel:** `ViralCut2_1.0.1_x64.dmg`
   * **macOS Apple Silicon (M1–M4):** `ViralCut2_1.0.1_aarch64.dmg`
3. Установите и запустите — FFmpeg, yt-dlp и Whisper уже встроены внутри.

---

## 🛠 Сборка из исходников

### Требования
* **Node.js 20+**
* **Rust (stable)**
* Внешние бинарники в `app/src-tauri/resources/` (`ffmpeg`, `ffprobe`, `yt-dlp`, `whisper/whisper-cli`, `models/ggml-small-q5_1.bin`) — при сборке через GitHub Actions они скачиваются и собираются автоматически.

### 1. Фронтенд (`app/web`)
```bash
cd app/web
npm ci
npm run typecheck
npm run lint
npm run test
npm run build
```

### 2. Десктопное приложение (Tauri v2)
```bash
# macOS
cargo tauri build --config app/src-tauri/tauri.macos.conf.json

# Windows
cargo tauri build --config app/src-tauri/tauri.windows.conf.json
```

---

## 🗺 Планы развития (Roadmap)

- [x] Релиз **v1.0.1** с автосборкой под Windows x64, macOS Intel и Apple Silicon
- [x] Автоподбор GPU на Windows (NVENC, AMF, QSV, Vulkan, MediaFoundation) + Whisper Vulkan
- [ ] **Караоке-субтитры** — пословная подсветка и динамическая анимация слов
- [ ] Менеджер загрузки моделей Whisper прямо из интерфейса

---

## 📄 Лицензия

Исходный код **ViralCut2** распространяется под лицензией [MIT](LICENSE).  
Релизные сборки включают сторонние компоненты под их собственными лицензиями:
* **FFmpeg** — GPL / LGPL
* **whisper.cpp** — MIT
* **yt-dlp** — Unlicense
