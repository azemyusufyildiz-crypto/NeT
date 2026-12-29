# 15. Dosya işlemleri

`std.fs` içindeki işlemler `Result` döndürür. Hata iletisi dosya yolunu içerir.

```yalin
use std.fs

fn main() -> ()! {
    let klasor = "gecici_ornek"
    fs.create_dir(klasor)?
    let yol = fs.join(klasor, "notlar.txt")

    fs.write(yol, "birinci satır\n")?
    fs.append(yol, "ikinci satır\n")?

    for (i, satir) in fs.read_lines(yol)?.iter().enumerate() { print("{i + 1}: {satir}") }

    print(fs.list_dir(klasor)?)
    print("{fs.size(yol)?} bayt, uzantı {fs.extension(yol)}")

    fs.remove(yol)?
    fs.remove_dir(klasor)?
    print(fs.exists(klasor))
    print(fs.read("yok.txt"))
    Ok(())
}
```
```çıktı
1: birinci satır
2: ikinci satır
["notlar.txt"]
29 bayt, uzantı Some("txt")
false
Err(yok.txt: bulunamadı)
```

- `read` dosyanın tamamını belleğe alır ve UTF-8 olduğunu denetler. İkili dosyalar için `read_bytes` ve `write_bytes` vardır.
- `remove_dir_all` klasörü **içindekilerle birlikte** siler, geri alınamaz.
- Parça parça (akış hâlinde) okuma henüz yoktur.

## Kullanıcıdan girdi

```yalin-parça
let ad = input("Adınız: ")
print("Merhaba {ad}")
while let Some(satir) = read_line() { print(satir.to_upper()) }
```

## JSON

```yalin
use std.json
use std.json.ToJson

fn main() -> ()! {
    let j = json.parse(`{"ad": "Ece", "notlar": [90, 85.5]}`)?
    print(j.get("ad").and_then(|x| x.as_text()))
    if let Some(l) = j.get("notlar").and_then(|x| x.as_array()) {
        for n in l { print(n) }
    }
    let yeni = json.object([("tamam", true.to_json()), ("sayılar", [1, 2].to_json())])
    print(yeni)
    print(json.parse("[1, 2"))
    Ok(())
}
```
```çıktı
Some("Ece")
90
85.5
{"tamam":true,"sayılar":[1,2]}
Err(JSON hatası (1:6): ',' veya ']' bekleniyordu)
```

JSON sayıları `Float` olarak saklanır; 2^53'ten büyük tamsayılar tam gösterilemez.
