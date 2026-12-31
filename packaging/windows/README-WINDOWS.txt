Ainsuca Music Player — Windows (7 / 8 / 8.1 / 10 / 11)
========================================================

Contenido del paquete portable:
  - ainsuca-desktop.exe   Interfaz gráfica (Iced + WinMM audio + SChannel TLS)
  - ainsuca.exe           CLI / TUI / diagnóstico (`ainsuca.exe doctor`)
  - ainsuca.ico           Ícono oficial de Ainsuca
  - ffmpeg.exe            (incluido si está presente en el build) para streaming y radio
  - README.md / LICENSE / CHANGELOG.md

Cómo usar:
  1. Extrae la carpeta completa donde prefieras (ej. C:\Programas\Ainsuca).
  2. Ejecuta `ainsuca-desktop.exe`.
  3. En Ajustes → Biblioteca, agrega únicamente las carpetas locales con tu música.
     Ainsuca nunca escanea todo tu disco por su cuenta.
  4. Datos guardados en: %LOCALAPPDATA%\Ainsuca\
     - library.db         (biblioteca y preferencias)
     - ainsuca.log        (log de diagnóstico rotativo)
     - cache\             (portadas en caché)

Notas por versión de Windows:
  - Windows 10 / 11 (x64): usa el paquete `ainsuca-*-windows-x86_64.zip`.
  - Windows 7 SP1 / 8 / 8.1 (x64): usa el paquete `ainsuca-*-win7-x86_64.zip`
    compilado con el target `x86_64-win7-windows-msvc` y salida de audio nativa WinMM.
    En Windows 7 asegúrate de tener habilitado TLS 1.2 (KB3140245) para radio/streaming HTTPS.
  - Si `ffmpeg.exe` no aparece en tu carpeta, colócalo junto a `ainsuca-desktop.exe` o en el PATH.

Reportes y código fuente:
  https://github.com/juantomoo/AinsucaMusicPlayer
