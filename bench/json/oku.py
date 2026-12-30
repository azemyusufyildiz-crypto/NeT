import json, time

s = "[" + ",".join('{"id":%d,"ad":"kisi %d","puan":%d.5,"ok":true}' % (i, i, i) for i in range(200000)) + "]"
for _ in range(2):
    t = time.perf_counter()
    j = json.loads(s)
    a = time.perf_counter()
    m = json.dumps(j, separators=(",", ":"), ensure_ascii=False)
    b = time.perf_counter()
print((a - t) * 1e3, (b - a) * 1e3, len(j))
