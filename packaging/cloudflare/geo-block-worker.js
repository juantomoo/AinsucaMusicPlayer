/* Cloudflare Worker — Bloqueo perimetral HTTP 451 para Israel (IL).
 * Úsalo al conectar un dominio propio delante de GitHub Pages con Cloudflare Proxy.
 */
export default {
  async fetch(request) {
    const country = String(request.cf?.country || "").toUpperCase();
    if (country === "IL") {
      return new Response(
        `<!doctype html><html lang="es"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Ainsuca — No disponible</title></head><body style="margin:0;background:#060605;color:#f7f4ef;font-family:system-ui,sans-serif;min-height:100vh;display:flex;align-items:center;justify-content:center;padding:24px"><main style="max-width:520px;padding:32px;border-radius:20px;background:rgba(255,248,235,0.05);border:1px solid rgba(255,246,232,0.14);text-align:center"><div style="color:#fccd5e;font-size:12px;letter-spacing:.08em;text-transform:uppercase;margin-bottom:12px">HTTP 451 · Región no disponible</div><h1 style="font-size:22px;margin:0 0 12px">Ainsuca no está disponible en tu región</h1><p style="color:#b9b2a7;font-size:14px;line-height:1.6">El acceso a esta aplicación web está restringido en Israel (IL) por política del proyecto.</p></main></body></html>`,
        {
          status: 451,
          headers: {
            "content-type": "text/html; charset=utf-8",
            "cache-control": "no-store",
            "x-region-policy": "restricted-IL",
          },
        }
      );
    }
    return fetch(request);
  },
};
