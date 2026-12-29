// node web/sina.js — web/dist içindeki derleyiciyle bütün örnekleri dener.
const { yalinDerleyici } = require("./derleyici.js"), { yalinCalistir } = require("./calisma.js"), { ORNEKLER } = require("./ornekler.js");
const fs = require("fs"), path = require("path");
(async () => {
  const d = await yalinDerleyici(fs.readFileSync(path.join(__dirname, "dist/yalin.wasm")));
  let kotu = 0;
  for (const o of ORNEKLER) {
    const r = await d.derle(o.kod);
    let cikti = "", kod = null;
    if (r.tamam) kod = await yalinCalistir(r.modul, { girdi: o.girdi, yaz: (_, m) => { cikti += m; } });
    const iyi = o.hatali ? !r.tamam : r.tamam && kod === 0 && !r.ileti && await d.bicimle(o.kod) === o.kod;
    if (!iyi) kotu++;
    console.log(`${iyi ? "tamam" : "BOZUK"} ${o.ad}${process.argv[2] || !iyi ? "\n" + r.ileti + cikti : ""}`);
  }
  process.exit(kotu ? 1 : 0);
})();
