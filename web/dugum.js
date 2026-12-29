// node web/dugum.js program.wasm  — wasm çıktısını komut satırında çalıştırır (testler için).
const { yalinCalistir } = require("./calisma.js");
const fs = require("fs");
const girdi = process.env.YALIN_GIRDI ?? "";
yalinCalistir(fs.readFileSync(process.argv[2]), { girdi, klasorler: ["build"], yaz: (fd, m) => fs.writeSync(fd, m) }).then(k => process.exit(k));
