const s = "[" + Array.from({ length: 200000 }, (_, i) => `{"id":${i},"ad":"kisi ${i}","puan":${i}.5,"ok":true}`).join(",") + "]";
let r;
for (let k = 0; k < 2; k++) {
  const t = performance.now();
  const j = JSON.parse(s);
  const a = performance.now();
  const m = JSON.stringify(j);
  const b = performance.now();
  r = `${a - t} ${b - a} ${j.length} ${m.length}`;
}
console.log(r);
