// node web/sina.js — web/dist içindeki derleyiciyle bütün örnekleri dener.
const { netDerleyici } = require("./derleyici.js"), { netCalistir } = require("./calisma.js"), { orneklerDilde } = require("./ornekler.js");
const fs = require("fs"), path = require("path");
(async () => {
  const wasm = fs.readFileSync(path.join(__dirname, "dist/net.wasm"));
  let kotu = 0;
  for (const en of [false, true]) {
  const d = await netDerleyici(wasm, en), cevir = await d.cevirici();
  for (const o of orneklerDilde(en)) {
    const r = await d.derle(o.kod);
    let cikti = "", kod = null;
    if (r.tamam) kod = await netCalistir(r.modul, { girdi: o.girdi, cevir, yaz: (_, m) => { cikti += m; } });
    const iyi = o.hatali ? !r.tamam : r.tamam && kod === 0 && !r.ileti && await d.bicimle(o.kod) === o.kod;
    if (!iyi) kotu++;
    console.log(`${iyi ? "tamam" : "BOZUK"} ${en ? "en" : "tr"} ${o.ad}${process.argv[2] || !iyi ? "\n" + r.ileti + cikti : ""}`);
  }
  const r = await d.derle('main()\n    l := [1]\n    print(l[3])\n');
  let m = "";
  await netCalistir(r.modul, { cevir, yaz: (_, x) => { m += x; } });
  const iyi = m.includes(en ? "panic: index out of bounds: 3 (length 1)" : "panik: indeks sınır dışında: 3 (uzunluk 1)");
  if (!iyi) kotu++;
  console.log(iyi ? "tamam" : "BOZUK", en ? "en" : "tr", "çalışma iletisi", iyi ? "" : m);
  }
  process.exit(kotu ? 1 : 0);
})();
