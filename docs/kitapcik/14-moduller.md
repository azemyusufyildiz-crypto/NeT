# 14. Modüller

Her `.yal` dosyası bir modüldür. `use` ile çağrılır:

```text
src/
  main.yal
  rapor.yal
  sekil/
    daire.yal
```

```yalin-parça
use rapor                    // rapor.yaz(...)
use sekil.daire              // daire.alan(...)
use sekil.daire.Daire        // yalnızca Daire
use rapor.{yaz, oku}         // birkaç öğe
use sekil.daire as d         // başka adla
use rapor.*                  // tüm genel öğeler
```

Yollar her zaman paketin `src` klasöründen başlar.

## Görünürlük

Tanımlar modüle özeldir. Dışarı açmak için `pub` yazın:

```yalin-parça
pub struct Hesap { pub sahip: String, bakiye: Int }   // bakiye dışarıdan görünmez

impl Hesap {
    pub fn yeni(sahip: String) -> Hesap { Hesap { sahip, bakiye: 0 } }
}
```

Özel alanı olan bir struct dışarıdan `{ }` ile kurulamaz. Böylece her zaman geçerli kalmasını sağlarsınız.

`pub use alt.Oge` başka modülün öğesini buradan da sunar.

## Standart modüller

```yalin
use std.{math, time}
use std.time.DateTime

fn main() {
    print(math.gcd(12, 18))
    print(DateTime.date(2024, 2, 29).unwrap().weekday_name())
    print(time.is_leap_year(2100))
}
```
```çıktı
6
Perşembe
false
```

`print`, `List`, `Map`, `Option` gibi temel öğeler `use` gerektirmez.
