// Derleyici modülünü (yalin.wasm) yükler; hem Worker içinde hem Node.js'te çalışır.
"use strict";
async function yalinDerleyici(bayt) {
  // Her derleme temiz bir örnekte yapılır: önceki programdan bellek kalmaz.
  const mod = await WebAssembly.compile(bayt);
  const cagir = async (ad, metin) => {
    const x = (await WebAssembly.instantiate(mod, {})).exports;
    const b = new TextEncoder().encode(metin), p = x.ayir(b.length);
    new Uint8Array(x.memory.buffer).set(b, p);
    const tamam = x[ad](p, b.length) === 1;
    return [tamam, new Uint8Array(x.memory.buffer).slice(x.sonuc(), x.sonuc() + x.sonuc_boyu())];
  };
  return {
    async derle(kaynak) {
      const [tamam, s] = await cagir("derle", kaynak);
      const n = new DataView(s.buffer).getUint32(0, true);
      return { tamam, ileti: new TextDecoder().decode(s.subarray(4, 4 + n)), modul: s.slice(4 + n) };
    },
    async bicimle(kaynak) {
      const [tamam, s] = await cagir("bicimle", kaynak);
      return tamam ? new TextDecoder().decode(s) : null;
    },
  };
}
if (typeof module !== "undefined") module.exports = { yalinDerleyici };
