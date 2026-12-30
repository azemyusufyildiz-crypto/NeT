// NeT çalışma zamanının tarayıcı karşılığı (crates/net_rt ile aynı arayüz).
// Farkları: iş parçacıkları açıldıkları anda sırayla çalışır, `sleep` saati ileri sarar,
// dosyalar bellekte tutulur, ağ yoktur. Node.js'te de çalışır (testler bunu kullanır).
"use strict";

class Cikis extends Error { constructor(kod) { super("çıkış " + kod); this.kod = kod; } }

// modul: Uint8Array; yaz(fd, metin): çıktı. Çıkış kodunu döndürür.
async function netCalistir(modul, { yaz, girdi = "", klasorler = [], cevir = s => s }) {
  const mod = await WebAssembly.compile(modul);
  let ex, buf, u8, dv, heap;
  const tara = () => { if (buf !== ex.memory.buffer) { buf = ex.memory.buffer; u8 = new Uint8Array(buf); dv = new DataView(buf); } };
  const N = Number, kod = new TextEncoder(), coz = new TextDecoder();

  // ---- bellek: ikinin kuvveti boylarda serbest listeler, 16 baytlık başlık
  const bos = new Array(32).fill(0);
  const malloc = n => {
    n = n >>> 0;
    const s = Math.max(4, 32 - Math.clz32(n - 1 | 0 || 1));
    const k = n <= 16 ? 4 : s;
    tara();
    let p = bos[k];
    if (p) { bos[k] = dv.getUint32(p, true); return p; }
    p = heap + 16;
    const son = p + 2 ** k;
    if (son > u8.length) {
      const sayfa = Math.max(Math.ceil((son - u8.length) / 65536), 64);
      if (son > 2 ** 30) return 0;
      try { ex.memory.grow(sayfa); } catch { return 0; }
      tara();
    }
    heap = son;
    dv.setUint32(p - 16, k, true);
    return p;
  };
  const free = p => { if (!p) return; tara(); const k = dv.getUint32(p - 16, true); dv.setUint32(p, bos[k], true); bos[k] = p; };

  // ---- metin
  const oku = (p, n) => { tara(); return u8.slice(N(p), N(p) + N(n)); };
  const metin = (p, n) => coz.decode(oku(p, n));
  const ver = (out, b) => {
    if (typeof b === "string") b = kod.encode(b);
    const p = b.length ? malloc(b.length) : 1;
    tara(); u8.set(b, b.length ? p : 0);
    const o = N(out);
    dv.setBigInt64(o, BigInt(p), true); dv.setBigInt64(o + 8, BigInt(b.length), true); dv.setBigInt64(o + 16, BigInt(b.length), true);
  };
  let hata = "";
  const bozuk = m => { hata = cevir(m); return -1n; };
  const panik = (m, yer) => { dok(); yaz(2, `${cevir("panik")}: ${m[0] === "\x01" ? cevir(m.slice(1)) : m}\n  --> ${yer}\n`); throw new Cikis(101); };

  // ---- çıktı
  let ara = [], arada = 0;
  const dok = () => {
    if (!arada) return;
    const t = new Uint8Array(arada); let i = 0;
    for (const b of ara) { t.set(b, i); i += b.length; }
    ara = []; arada = 0; yaz(1, new TextDecoder().decode(t));
  };

  // ---- sayı
  const basamakli = (f, p) => {           // Rust'ın {:.p} biçimi: tam değer, eşitlikte çifte yuvarla
    if (!isFinite(f)) return f !== f ? "NaN" : f < 0 ? "-inf" : "inf";
    const v = new DataView(new ArrayBuffer(8)); v.setFloat64(0, f);
    const b = v.getBigUint64(0), eksi = b >> 63n, us = N(b >> 52n & 2047n), m = (b & (1n << 52n) - 1n) | (us ? 1n << 52n : 0n);
    const e = (us || 1) - 1075, pay = m * 10n ** BigInt(p) * (e > 0 ? 1n << BigInt(e) : 1n), payda = e < 0 ? 1n << BigInt(-e) : 1n;
    let q = pay / payda; const r = (pay % payda) * 2n;
    if (r > payda || r === payda && q & 1n) q++;
    const s = q.toString().padStart(p + 1, "0");
    return (eksi ? "-" : "") + (p ? s.slice(0, -p) + "." + s.slice(-p) : s);
  };
  const goster = f => {
    if (f !== f) return "NaN";
    if (!isFinite(f)) return f < 0 ? "-inf" : "inf";
    const a = Math.abs(f);
    if (a && (a < 1e-5 || a >= 1e16)) return f.toExponential().replace("+", "");
    const s = a >= 1e-6 || !a ? String(a) : a.toFixed(20).replace(/0+$/, "");
    return (f < 0 || Object.is(f, -0) ? "-" : "") + (s.includes(".") ? s : s + ".0");
  };
  const harf = c => { try { return String.fromCodePoint(c); } catch { return "\ufffd"; } };
  const tek = (c, s) => [...s].length === 1 ? s.codePointAt(0) : c;

  // ---- iş parçacığı ve kilit
  const kilit = new Map(); let sira = 1;
  const donma = "\x01tarayıcıda iş parçacıkları sırayla çalışır; bu program bir diğerini beklerken kilitlendi";
  const cagir = (tablo, i, ...a) => { tara(); return ex.table.get(N(dv.getBigInt64(tablo + 8 * i, true)))(...a); };
  const kosDyn = p => {                   // DynFn { veri, tablo } -> çağır, yok et
    tara();
    const d = dv.getBigInt64(N(p), true), t = N(dv.getBigInt64(N(p) + 8, true));
    cagir(t, 1, d); cagir(t, 0, d); free(N(p));
  };

  // ---- zaman ve async
  let ileri = 0;                          // sarılan süre (ns)
  const ilk = performance.now();
  const simdi = () => BigInt(Math.round((performance.now() - ilk) * 1e6 + ileri));
  const yur = []; const SON = 2n ** 63n - 1n;
  const ust = () => yur[yur.length - 1];
  const boru = new Map(), acik = new Map();

  // ---- bellekteki dosyalar: yol -> Uint8Array ya da null (klasör)
  const dosya = new Map([["", null]]), an = new Map();
  const yol = (p, n) => metin(p, n).split("/").filter(x => x && x !== ".").join("/");
  const ata = y => y.includes("/") ? y.slice(0, y.lastIndexOf("/")) : "";
  const alt = y => [...dosya.keys()].filter(k => k !== y && (y === "" || k.startsWith(y + "/")));
  const koy = (y, b) => { if (dosya.get(ata(y)) !== null) return false; dosya.set(y, b); an.set(y, Date.now()); return true; };
  klasorler.forEach(k => koy(k, null));
  const YOK = "bulunamadı", AG = "tarayıcıda ağ yok";
  const satirlar = girdi === "" ? [] : girdi.replace(/\n$/, "").split("\n");

  const env = {
    malloc, free,
    calloc: (a, b) => { const p = malloc(a * b); tara(); u8.fill(0, p, p + a * b); return p; },
    memcmp: (a, b, n) => { tara(); for (let i = 0; i < n; i++) { const d = u8[a + i] - u8[b + i]; if (d) return d; } return 0; },
    fmod: (a, b) => a % b,
    round: x => x < 0 ? -Math.floor(-x + 0.5) : Math.floor(x + 0.5) - (x === 0.49999999999999994 ? 1 : 0),
    y_stack_overflow: () => { throw new RangeError("yığın"); },
    y_last_error: o => ver(o, hata),
    y_local: (p, n, o) => ver(o, cevir(metin(p, n))),
    y_init() {}, y_flush: dok,
    y_exit_flush: k => { dok(); return k; },
    y_exit: k => { dok(); throw new Cikis(N(k) & 255); },
    y_panic: (p, n, y) => { tara(); let e = N(y); const b = e; if (e) while (u8[e]) e++; panik(metin(p, n), b ? metin(b, e - b) : cevir("<bilinmiyor>")); },
    y_args_len: () => 1n, y_arg: (i, o) => ver(o, "program"),
    y_env_get: () => 0n, y_cwd: o => { ver(o, "/"); return 0n; }, y_os_name: o => ver(o, "tarayıcı"), y_pid: () => 1n,
    y_run: () => bozuk("tarayıcıda program çalıştırılamaz"),
    y_write: (fd, p, n) => {
      const b = oku(p, n);
      if (fd === 2n) { dok(); yaz(2, coz.decode(b)); return; }
      ara.push(b); arada += b.length;
      if (arada > 65536) dok();
    },
    y_read_line: o => { dok(); if (!satirlar.length) return 0n; ver(o, satirlar.shift().replace(/\r$/, "")); return 1n; },
    y_float_show: (f, p, o) => ver(o, p >= 0n ? basamakli(f, N(p)) : goster(f)),
    y_float_parse: (p, n, o) => {
      const s = metin(p, n); let f;
      if (/^[+-]?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?$/i.test(s)) f = Number(s);
      else { const m = /^([+-]?)(inf|infinity|nan)$/i.exec(s); if (!m) return 0n; f = m[2].toLowerCase() === "nan" ? NaN : m[1] === "-" ? -Infinity : Infinity; }
      tara(); dv.setFloat64(N(o), f, true); return 1n;
    },
    y_char_upper: c => tek(c, harf(c).toUpperCase()),
    y_char_lower: c => c === 0x130 ? 105 : tek(c, harf(c).toLowerCase()),
    y_char_class: c => { const s = harf(c); return BigInt(/\p{Alphabetic}/u.test(s) | /\p{N}/u.test(s) << 1 | /\p{White_Space}/u.test(s) << 2 | /\p{Uppercase}/u.test(s) << 3 | /\p{Lowercase}/u.test(s) << 4); },
    y_utf8_valid: (p, n) => { try { new TextDecoder("utf-8", { fatal: true }).decode(oku(p, n)); return 1n; } catch { return 0n; } },
    y_now_ms: () => BigInt(Date.now() + Math.floor(ileri / 1e6)), y_mono_ns: simdi,
    y_sleep_ms: ms => { if (ms > 0n) ileri += N(ms) * 1e6; },
    y_seed: () => crypto.getRandomValues(new BigInt64Array(1))[0],
    y_entropy: () => crypto.getRandomValues(new BigInt64Array(1))[0],
    y_cpu_count: () => 1n,
    y_thread_spawn: p => { kosDyn(p); return 1n; }, y_thread_join() {}, y_thread_detach() {},
    y_lock_new: () => { kilit.set(sira, false); return BigInt(sira++); }, y_lock_free: l => { kilit.delete(N(l)); },
    y_lock: l => { if (kilit.get(N(l))) panik(donma, "Mutex.lock"); kilit.set(N(l), true); },
    y_try_lock: l => { if (kilit.get(N(l))) return 0n; kilit.set(N(l), true); return 1n; },
    y_unlock: l => { kilit.set(N(l), false); }, y_lock_wait: () => panik(donma, "bekleme"), y_lock_notify() {},
    y_exec_enter: () => { yur.push({ t: SON, g: [] }); }, y_exec_leave: () => { yur.pop(); },
    y_task_push: p => { if (!ust()) return 0n; ust().g.push(p); return 1n; },
    y_task_pop: () => ust()?.g.shift() ?? 0n, y_task_count: () => BigInt(ust()?.g.length ?? 0),
    y_wake_hint: t => { const u = ust(); if (u && t < u.t) u.t = t; }, y_wake_fd() {},
    y_wake_wait: () => { const u = ust(); if (!u) return; const d = u.t - simdi(); if (u.t !== SON && d > 0n) ileri += N(d); u.t = SON; },
    y_pipe: (a, b) => { const i = sira++, j = sira++; boru.set(i, j); boru.set(j, i); tara(); dv.setBigInt64(N(a), BigInt(i), true); dv.setBigInt64(N(b), BigInt(j), true); return 0n; },
    y_tcp_try_read: fd => boru.has(N(fd)) ? boru.has(boru.get(N(fd))) ? -2n : 0n : bozuk(AG),
    y_tcp_close: fd => { boru.delete(N(fd)); },
    y_fs_read: (p, n, o) => { const d = dosya.get(yol(p, n)); if (!d) return bozuk(d === null ? "Is a directory (os error 21)" : YOK); ver(o, d); return 0n; },
    y_fs_write: (p, n, d, dn, ek) => {
      const y = yol(p, n), e = dosya.get(y); let b = oku(d, dn);
      if (e === null) return bozuk("Is a directory (os error 21)");
      if (ek === 1n && e) { const t = new Uint8Array(e.length + b.length); t.set(e); t.set(b, e.length); b = t; }
      return koy(y, b) ? 0n : bozuk(YOK);
    },
    y_file_open: (p, n, kip) => {
      const y = yol(p, n), d = dosya.get(y);
      if (d === null) return bozuk("Is a directory (os error 21)");
      if (kip === 0n && !d || (kip === 1n || !d) && !koy(y, new Uint8Array(0))) return bozuk(YOK);
      acik.set(sira, { y, k: 0 }); return BigInt(sira++);
    },
    y_file_read: (fd, p, n) => {
      const f = acik.get(N(fd)), b = (dosya.get(f.y) ?? new Uint8Array(0)).subarray(f.k, f.k + N(n));
      tara(); u8.set(b, N(p)); f.k += b.length; return BigInt(b.length);
    },
    y_file_write: (fd, p, n) => {
      const f = acik.get(N(fd)), e = dosya.get(f.y) ?? new Uint8Array(0), b = oku(p, n), t = new Uint8Array(e.length + b.length);
      t.set(e); t.set(b, e.length); dosya.set(f.y, t); return 0n;
    },
    y_file_seek: (fd, k) => { acik.get(N(fd)).k = N(k); return 0n; },
    y_file_close: fd => { acik.delete(N(fd)); },
    y_fs_kind: (p, n) => { const d = dosya.get(yol(p, n)); return d === undefined ? 0n : d ? 1n : 2n; },
    y_fs_size: (p, n) => { const d = dosya.get(yol(p, n)); return d === undefined ? bozuk(YOK) : BigInt(d?.length ?? 0); },
    y_fs_modified: (p, n) => { const y = yol(p, n); return dosya.has(y) ? BigInt(an.get(y) ?? 0) : bozuk(YOK); },
    y_fs_op: (op, p, n) => {
      const y = yol(p, n), d = dosya.get(y);
      if (op === 1n) { let q = ""; for (const x of y.split("/")) { q = q ? q + "/" + x : x; if (dosya.get(q)) return bozuk("zaten var"); if (!dosya.has(q)) koy(q, null); } return 0n; }
      if (d === undefined || !y) return bozuk(YOK);
      if (op === 0n && !d) return bozuk("Is a directory (os error 21)");
      if (op !== 0n && d) return bozuk("Not a directory (os error 20)");
      if (op === 2n && alt(y).length) return bozuk("Directory not empty (os error 39)");
      for (const k of alt(y)) dosya.delete(k);
      dosya.delete(y); return 0n;
    },
    y_fs_op2: (op, a, an_, b, bn) => {
      const x = yol(a, an_), y = yol(b, bn), d = dosya.get(x);
      if (d === undefined) return bozuk(YOK);
      if (!koy(y, d)) return bozuk(YOK);
      if (op === 0n && x !== y) { for (const k of alt(x)) { dosya.set(y + k.slice(x.length), dosya.get(k)); dosya.delete(k); } dosya.delete(x); }
      return 0n;
    },
    y_fs_list: (p, n, o) => {
      const y = yol(p, n); if (dosya.get(y) !== null) return bozuk(YOK);
      const v = alt(y).filter(k => ata(k) === y).map(k => k.slice(k.lastIndexOf("/") + 1)).sort();
      ver(o, v.join("\0")); return BigInt(v.length);
    },
  };
  for (const { name: ad } of WebAssembly.Module.imports(mod)) {
    if (env[ad]) continue;
    if (ad.startsWith("y_tcp")) env[ad] = () => bozuk(AG);
    else if (typeof Math[ad] === "function") env[ad] = Math[ad];
    else env[ad] = () => panik(`\x01'${ad}' tarayıcıda yok`, "extern fn");
  }
  ex = (await WebAssembly.instantiate(mod, { env })).exports;
  heap = ex.heap.value;
  try { return ex.main(0, 0n); } catch (e) {
    if (e instanceof Cikis) return e.kod;
    dok();
    if (e instanceof RangeError || /stack|recursion/i.test(e.message)) { yaz(2, cevir("yığın taştı: sonsuz özyineleme olabilir") + "\n"); return 134; }
    throw e;
  }
}
if (typeof module !== "undefined") module.exports = { netCalistir };
