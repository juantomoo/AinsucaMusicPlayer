/* Ainsuca — Control de disponibilidad regional (client-side).
 * Bloquea el acceso y la reproducción cuando la región detectada es Israel (IL).
 * Nota: GitHub Pages es hosting estático y no permite bloqueo geo-IP HTTP en servidor;
 * para HTTP 451 perimetral usa packaging/cloudflare/geo-block-worker.js.
 */
(function () {
  "use strict";

  const BLOCKED_COUNTRY = "IL";
  const BLOCKED_TZS = new Set(["Asia/Jerusalem", "Asia/Tel_Aviv"]);
  const CACHE_KEY = "ainsuca_geo_cc_v1";

  function isBlockedLocale() {
    try {
      const langs = (navigator.languages && navigator.languages.length
        ? navigator.languages
        : [navigator.language || ""]);
      return langs.some((l) => /(^|[-_])il($|[-_])/i.test(String(l || "").trim()));
    } catch (_) {
      return false;
    }
  }

  function isBlockedTimezone() {
    try {
      const tz = Intl.DateTimeFormat().resolvedOptions().timeZone || "";
      return BLOCKED_TZS.has(tz);
    } catch (_) {
      return false;
    }
  }

  function renderBlockedScreen(reason) {
    window.__AINSUCA_REGION_BLOCKED__ = true;
    try {
      const audio = document.getElementById("audio-el");
      if (audio) {
        audio.pause();
        audio.removeAttribute("src");
      }
    } catch (_) {}

    const show = () => {
      document.documentElement.setAttribute("data-region-blocked", "IL");
      document.body.innerHTML = "";
      document.body.style.margin = "0";
      document.body.style.background = "#060605";
      document.body.style.color = "#f7f4ef";
      document.body.style.fontFamily = 'system-ui, -apple-system, "Segoe UI", sans-serif';
      document.body.style.minHeight = "100vh";
      document.body.style.display = "flex";
      document.body.style.alignItems = "center";
      document.body.style.justifyContent = "center";
      document.body.style.padding = "24px";

      const box = document.createElement("main");
      box.style.maxWidth = "520px";
      box.style.width = "100%";
      box.style.padding = "32px";
      box.style.borderRadius = "20px";
      box.style.background = "rgba(255,248,235,0.05)";
      box.style.border = "1px solid rgba(255,246,232,0.14)";
      box.style.textAlign = "center";

      const code = document.createElement("div");
      code.textContent = "HTTP 451 · Región no disponible";
      code.style.fontSize = "12px";
      code.style.letterSpacing = "0.08em";
      code.style.textTransform = "uppercase";
      code.style.color = "#fccd5e";
      code.style.marginBottom = "12px";

      const h1 = document.createElement("h1");
      h1.textContent = "Ainsuca no está disponible en tu región";
      h1.style.fontSize = "22px";
      h1.style.margin = "0 0 12px";

      const pEs = document.createElement("p");
      pEs.textContent =
        "El acceso a esta aplicación web y a su distribución está restringido en Israel (IL) por política del proyecto.";
      pEs.style.color = "#b9b2a7";
      pEs.style.fontSize = "14px";
      pEs.style.lineHeight = "1.6";
      pEs.style.margin = "0 0 10px";

      const pEn = document.createElement("p");
      pEn.textContent =
        "Access to Ainsuca and its distribution is unavailable in Israel (IL) under the project's distribution policy.";
      pEn.style.color = "#847d73";
      pEn.style.fontSize = "13px";
      pEn.style.lineHeight = "1.5";
      pEn.style.margin = "0";

      if (reason) {
        box.setAttribute("data-reason", reason);
      }
      box.append(code, h1, pEs, pEn);
      document.body.appendChild(box);
    };

    if (document.body) show();
    else document.addEventListener("DOMContentLoaded", show, { once: true });
  }

  if (isBlockedTimezone() || isBlockedLocale()) {
    renderBlockedScreen("client-locale-tz");
    return;
  }

  try {
    const cached = sessionStorage.getItem(CACHE_KEY);
    if (cached === BLOCKED_COUNTRY) {
      renderBlockedScreen("geo-cache");
      return;
    }
    if (cached && cached.length === 2) {
      return;
    }
  } catch (_) {}

  // Verificación geo-IP ligera en segundo plano (sin bloquear carga si no hay red).
  const ctrl = typeof AbortController === "function" ? new AbortController() : null;
  const timer = ctrl ? setTimeout(() => ctrl.abort(), 3500) : null;
  fetch("https://api.country.is/", ctrl ? { signal: ctrl.signal, cache: "no-store" } : { cache: "no-store" })
    .then((r) => (r.ok ? r.json() : null))
    .then((data) => {
      if (timer) clearTimeout(timer);
      const cc = String(data?.country || "").trim().toUpperCase();
      if (cc.length === 2) {
        try { sessionStorage.setItem(CACHE_KEY, cc); } catch (_) {}
      }
      if (cc === BLOCKED_COUNTRY) {
        renderBlockedScreen("geo-ip");
      }
    })
    .catch(() => {
      if (timer) clearTimeout(timer);
    });
})();
