# 21. Örnek projeler

Tamamı `examples/` klasöründedir ve `yalin run examples/<ad>.yal` ile çalışır.

| Dosya | Gösterdiği konular |
|---|---|
| `merhaba.yal` | ilk program |
| `sekiller.yal` | trait, generic, `dyn`, makro |
| `hesap_makinesi.yal` | ifade çözümleyici, `Box`, hata iletimi, testler |
| `yapilacaklar.yal` | JSON ile kalıcı veri |
| `yasam_oyunu.yal` | listeler ve `match` |
| `paralel_asal.yal` | iş parçacığı, kanal, `Atomic` |
| `async_gorevler.yal` | async, zaman aşımı, iptal |
| `web_sunucu.yal` | TCP ve HTTP sunucusu |
| `paket_ornegi/` | iki paketli proje |

## Adım adım: kelime sayacı

Amaç: bir metindeki en sık kelimeleri bulmak. Önce işi yapan fonksiyonu yazalım:

```yalin
fn say(metin: &String) -> Map[String, Int] {
    var m = Map.new()
    for k in metin.to_lower().words() {
        // Kelime yoksa 0 ekler, sonra değerine 1 ekleriz.
        *m.get_or_insert(k.clone(), || 0) += 1
    }
    m
}

fn en_siklar(m: &Map[String, Int], n: Int) -> List[(String, Int)] {
    var l = m.iter().map(|(k, v)| (k.clone(), *v)).collect()
    // Önce sayıya göre azalan, eşitse alfabetik.
    l.sort_by(|a, b| if a.1 != b.1 { b.1 - a.1 } else { a.0.cmp(&b.0) })
    l.truncate(n)
    l
}

fn main() {
    let metin = "bir berber bir berbere gel beraber bir berber dükkanı açalım demiş"
    for (kelime, sayi) in en_siklar(&say(metin), 3) { print("{kelime:<10} {sayi}") }
}

test "boş metin" { assert(say("").is_empty()) }
```
```çıktı
bir        3
berber     2
açalım     1
```

Dikkat edilecek noktalar:

1. `say` metni **ödünç** alır, çünkü yalnızca okur.
2. `k.clone()` gereklidir: döngü kelimeleri ödünç verir, harita ise sahibi olmak ister.
3. `en_siklar` haritayı bozmadan yeni bir liste üretir.
4. Test hemen kodun yanındadır.

Alıştırma: metni `os.args()` ile verilen dosyadan okuyun. `fs.read(...)?` kullanın ve `main`i `()!` döndürecek biçimde değiştirin.
