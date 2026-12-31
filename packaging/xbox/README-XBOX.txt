Ainsuca Music Player — Xbox One / Xbox Series X|S
==================================================

Opción 1 — Sin modo desarrollador (inmediata en cualquier Xbox Retail):
  1. Abre Microsoft Edge en tu Xbox.
  2. Navega a: https://juantomoo.github.io/AinsucaMusicPlayer/app/
  3. Usa el control o teclado para reproducir Streaming, Radio en vivo y Letras.

Opción 2 — Instalar paquete .appx en Xbox Dev Mode (sideload):
  1. Instala la app oficial "Xbox Dev Mode" desde Microsoft Store y activa Dev Home.
  2. En un PC en la misma red, abre la dirección que muestra Dev Home (Device Portal,
     por ejemplo https://192.168.1.50:11443).
  3. Ve a "My apps" → "Add" y selecciona `Ainsuca-xbox-*.appx` (incluido en el release).
  4. Si se solicita el certificado, instala `Ainsuca-xbox-dev.cer` incluido en el paquete.
  5. Abre Ainsuca desde Dev Home.

Nota para Xbox Retail Store:
  Para aparecer en la tienda pública de Xbox sin Dev Mode es necesario publicar
  el paquete firmado desde una cuenta de Microsoft Partner Center (también compatible
  con PWABuilder usando la URL https://juantomoo.github.io/AinsucaMusicPlayer/app/).
