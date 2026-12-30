# DevTools y control autónomo de GUI (`ainsuca ui` y `ainsuca mcp`)

Así como Chrome DevTools permite inspeccionar y controlar un navegador, Ainsuca incluye su propio canal nativo de depuración y automatización para la aplicación de escritorio (**`ainsuca-desktop`**), la PWA y Android.

## 1. CLI directo (`ainsuca ui`)

Con `ainsuca-desktop` abierto (se conecta vía `$XDG_RUNTIME_DIR/ainsuca.sock`, modo `0600`):

```bash
# Estado completo de la GUI (ventana, página, tema, idioma, biblioteca, stream, radio, descargas, letras, actualizador)
ainsuca --json ui snapshot

# Captura PNG real de la ventana (nativa de Iced; funciona en Wayland y X11 sin diálogos)
ainsuca --json ui screenshot /tmp/ainsuca.png

# Redimensionar ventana (probar layouts escritorio / tablet / móvil)
# Nota: en Wayland algunos compositores (p. ej. KWin) pueden limitar o ignorar resize del cliente.
ainsuca --json ui resize 390 844
ainsuca --json ui resize 1280 800

# Cambiar apariencia e idioma en vivo (6 temas, 6 acentos, tarjetas, esquinas, tipografía, halos, lang)
ainsuca --json ui theme --theme oled --accent violet --card-style open --font-scale 1.05 --lang en

# Disparar acciones de interfaz
ainsuca --json ui action check_update
ainsuca --json ui action open_explore
ainsuca --json ui action stream_search '{"query":"Depeche Mode"}'
ainsuca --json ui action radio_category '{"category":"somafm"}'
ainsuca --json ui action queue_tab '{"tab":"downloads"}'
ainsuca --json ui action stage_mode '{"mode":"lyrics"}'
ainsuca --json ui action toggle_info

# Diagnóstico completo del entorno en PC (ffmpeg, pw-cat, yt-dlp, DB, socket IPC, log)
ainsuca doctor
ainsuca --json doctor

# Lanzar escritorio con trazas detalladas en terminal (además de ~/.local/state/ainsuca/ainsuca.log)
AINSUCA_DEBUG=1 ainsuca-desktop

# Leer (o limpiar) registro circular de eventos, toasts y errores
ainsuca --json ui logs
ainsuca --json ui logs --clear
```

## 2. Servidor MCP nativo (`ainsuca mcp`)

`ainsuca mcp` expone un servidor **MCP stdio (JSON-RPC 2.0)** sin dependencias externas para conectar agentes de IA (Antigravity, Claude Code, OpenCode, etc.):

```json
{
  "mcpServers": {
    "ainsuca-devtools": {
      "command": "/home/juan/.local/bin/ainsuca",
      "args": ["mcp"]
    }
  }
}
```

Herramientas expuestas:
- `ainsuca_ui_snapshot`
- `ainsuca_ui_screenshot`
- `ainsuca_ui_resize`
- `ainsuca_ui_navigate`
- `ainsuca_ui_theme`
- `ainsuca_ui_action`
- `ainsuca_ui_logs`
- `ainsuca_playback`
- `ainsuca_update_check`

## 3. PWA y Android WebView

- **PWA (`apps/ainsuca-web/`):** compatible directamente con **Chrome DevTools MCP**; además expone `window.ainsucaGetDebugState()` para lectura rápida del estado sin tocar el DOM.
- **Android APK (`org.ainsuca.player`):** `WebView.setWebContentsDebuggingEnabled(...)` se activa **únicamente** cuando el APK tiene `FLAG_DEBUGGABLE` (las builds de release permanecen endurecidas). En pruebas sobre USB también pueden usarse extras de `am start` (`--es open_tab`, `--es open_stream_source`).
