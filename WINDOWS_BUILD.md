# Сборка ViralCut2 под Windows

## Что уже готово (в папке refactor)

| Ресурс | Путь | Статус |
|--------|------|--------|
| ffmpeg.exe | `app/src-tauri/resources/ffmpeg.exe` | ✅ 172 MB |
| ffprobe.exe | `app/src-tauri/resources/ffprobe.exe` | ✅ 172 MB |
| yt-dlp.exe | `app/src-tauri/resources/yt-dlp.exe` | ✅ 23 MB |

Конфиги (`tauri.conf.json`, `tauri.windows.conf.json`) уже обновлены с `.exe` записями.
Код в `src/main.rs` исправлен: `RunEvent::Reopen` обёрнут в `#[cfg(target_os = "macos")]`.

## Что нужно на Windows машине

### 1. Установите Visual Studio Build Tools
Скачайте с: https://visualstudio.microsoft.com/downloads/#build-tools-for-visual-studio-2022

При установке выберите workload:
- **Desktop development with C++** (Разработка классических приложений на C++)

Это установит `link.exe` и необходимые `.lib` библиотеки (kernel32.lib, ntdll.lib и др.).

### 2. Установите Rust
Скачайте с: https://rustup.rs/

После установки добавьте цель для Windows:
```powershell
rustup target add x86_64-pc-windows-msvc
```

### 3. Установите Node.js
Скачайте с: https://nodejs.org/ (LTS версия)

## Шаги сборки

Откройте PowerShell или Командную строку от имени администратора:

```powershell
# Перейдите в папку проекта
cd C:\путь\к\ViralCut2-refactor

# Установите зависимости веб-интерфейса
cd app/web
npm install

# Соберите фронтенд
npm run build

# Вернитесь в src-tauri и соберите приложение
cd ../src-tauri
cargo tauri build --target x86_64-pc-windows-msvc
```

## Где найти готовый инсталлятор

После успешной сборки файлы будут в:
```
app/src-tauri/target/x86_64-pc-windows-msvc/release/bundle/
├── msi/ViralCut2_1.0.0_x64.msi      # MSI инсталлятор
└── nsis/ViralCut2_1.0.0_x64.exe     # EXE инсталлятор
```

## Возможные проблемы

| Ошибка | Решение |
|--------|---------|
| `link.exe not found` | Установите Visual Studio Build Tools с workload "Desktop development with C++" |
| `cargo: command not found` | Установите Rust с rustup.rs |
| `npm: command not found` | Установите Node.js |
| `tauri: command not found` | Выполните `cargo install tauri-cli` |

## Примечание

Сборку нельзя выполнить на macOS, так как линковщик `link.exe` и Windows `.lib` библиотеки доступны только на Windows.