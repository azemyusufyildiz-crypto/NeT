// Derleyici modülünü (net.wasm) yükler; hem Worker içinde hem Node.js'te çalışır.
"use strict";
async function netDerleyici(bayt, ingilizce = false) {
  // Her derleme temiz bir örnekte yapılır: önceki programdan bellek kalmaz.
  const mod = await WebAssembly.compile(bayt);
  const ac = async () => { const x = (await WebAssembly.instantiate(mod, {})).exports; x.dil(ingilizce ? 1 : 0); return x; };
  const cagir = async (ad, metin) => {
    const x = await ac();
    const b = new TextEncoder().encode(metin), p = x.ayir(b.length);
    new Uint8Array(x.memory.buffer).set(b, p);
    const tamam = x[ad](p, b.length) === 1;
    return [tamam, new Uint8Array(x.memory.buffer).slice(x.sonuc(), x.sonuc() + x.sonuc_boyu())];
  };
  return {
    // Çalışan programın iletileri için eşzamanlı çevirici.
    async cevirici() {
      if (!ingilizce) return s => s;
      const x = await ac();
      return s => {
        const b = new TextEncoder().encode(s), p = x.ayir(b.length);
        new Uint8Array(x.memory.buffer).set(b, p);
        x.cevir(p, b.length);
        return new TextDecoder().decode(new Uint8Array(x.memory.buffer).slice(x.sonuc(), x.sonuc() + x.sonuc_boyu()));
      };
    },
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
if (typeof module !== "undefined") module.exports = { netDerleyici };
