# prelude.yal içindeki tamsayı/float uygulamalarını üretir (tekrarı elle yazmamak için).
ints=["Int","I8","I16","I32","Byte","U16","U32","U64"]
o=["\n// ---- Bu noktadan sonrası std/prelude.py ile üretilir ----\n"]
R={"Int":(-2**63,2**63-1),"I8":(-128,127),"I16":(-2**15,2**15-1),"I32":(-2**31,2**31-1),"Byte":(0,255),"U16":(0,2**16-1),"U32":(0,2**32-1),"U64":(0,2**64-1)}
for t in ints:
    lo,hi=R[t]; s=lo<0
    show = "int_show(*self as Int, out)" if t!="U64" else "uint_show(*self, out)"
    absf=f"""    /// Mutlak değer.
    pub fn abs(self) -> {t} {{ if self < 0 {{ -self }} else {{ self }} }}
    /// İşaret: -1, 0 ya da 1.
    pub fn sign(self) -> {t} {{ if self < 0 {{ -1 }} else if self > 0 {{ 1 }} else {{ 0 }} }}
""" if s else ""
    o.append(f"""
impl {t} {{
    pub fn min_value() -> {t} {{ {lo} }}
    pub fn max_value() -> {t} {{ {hi} }}
{absf}    pub fn min(self, other: {t}) -> {t} {{ if other < self {{ other }} else {{ self }} }}
    pub fn max(self, other: {t}) -> {t} {{ if other > self {{ other }} else {{ self }} }}
    pub fn clamp(self, low: {t}, high: {t}) -> {t} {{ self.max(low).min(high) }}
    /// Tamsayı üs alma; taşarsa panikler (release'te sarar).
    pub fn pow(self, exp: Int) -> {t} {{
        var r: {t} = 1
        var b = self
        var e = exp
        while e > 0 {{
            if e & 1 == 1 {{ r *= b }}
            e >>= 1
            if e > 0 {{ b *= b }}
        }}
        r
    }}
    /// Taşma olursa None döner.
    pub fn checked_add(self, other: {t}) -> {t}? {{ if add_overflows(self, other) {{ None }} else {{ Some(wrapping_add(self, other)) }} }}
    pub fn checked_sub(self, other: {t}) -> {t}? {{ if sub_overflows(self, other) {{ None }} else {{ Some(wrapping_sub(self, other)) }} }}
    pub fn checked_mul(self, other: {t}) -> {t}? {{ if mul_overflows(self, other) {{ None }} else {{ Some(wrapping_mul(self, other)) }} }}
    pub fn wrapping_add(self, other: {t}) -> {t} {{ wrapping_add(self, other) }}
    pub fn wrapping_sub(self, other: {t}) -> {t} {{ wrapping_sub(self, other) }}
    pub fn wrapping_mul(self, other: {t}) -> {t} {{ wrapping_mul(self, other) }}
    pub fn to_string(self) -> String {{ to_string(&self) }}
}}
impl Show for {t} {{ fn show(&self, out: &mut String) {{ {show} }} }}
impl Eq for {t} {{ fn eq(&self, other: &Self) -> Bool {{ *self == *other }} }}
impl Ord for {t} {{ fn cmp(&self, other: &Self) -> Int {{ if *self < *other {{ -1 }} else if *self > *other {{ 1 }} else {{ 0 }} }} }}
impl Hash for {t} {{ fn hash(&self) -> U64 {{ hash_mix(0, *self as U64) }} }}
impl Clone for {t} {{ fn clone(&self) -> Self {{ *self }} }}
impl Default for {t} {{ fn default() -> Self {{ 0 }} }}
impl Add for {t} {{ fn add(&self, other: &Self) -> Self {{ *self + *other }} }}
impl Sub for {t} {{ fn sub(&self, other: &Self) -> Self {{ *self - *other }} }}
impl Mul for {t} {{ fn mul(&self, other: &Self) -> Self {{ *self * *other }} }}
impl Div for {t} {{ fn div(&self, other: &Self) -> Self {{ *self / *other }} }}
impl Rem for {t} {{ fn rem(&self, other: &Self) -> Self {{ *self % *other }} }}
impl Summable[{t}] for {t} {{ fn zero() -> {t} {{ 0 }}  fn add_to(self, acc: {t}) -> {t} {{ acc + self }} }}""")
    o.append("" if not s else f"impl Neg for {t} {{ fn neg(&self) -> Self {{ -*self }} }}")
for t in ["Float","F32"]:
    o.append(f"""
impl Show for {t} {{ fn show(&self, out: &mut String) {{ float_show(*self as Float, -1, out) }} }}
impl Eq for {t} {{ fn eq(&self, other: &Self) -> Bool {{ *self == *other }} }}
/// NaN tüm sayılardan büyük sayılır; böylece sıralama her zaman tanımlıdır.
impl Ord for {t} {{
    fn cmp(&self, other: &Self) -> Int {{
        if *self < *other {{ -1 }} else if *self > *other {{ 1 }} else if *self == *other {{ 0 }} else {{ (*self != *self) as Int - (*other != *other) as Int }}
    }}
}}
impl Clone for {t} {{ fn clone(&self) -> Self {{ *self }} }}
impl Default for {t} {{ fn default() -> Self {{ 0.0 }} }}
impl Add for {t} {{ fn add(&self, other: &Self) -> Self {{ *self + *other }} }}
impl Sub for {t} {{ fn sub(&self, other: &Self) -> Self {{ *self - *other }} }}
impl Mul for {t} {{ fn mul(&self, other: &Self) -> Self {{ *self * *other }} }}
impl Div for {t} {{ fn div(&self, other: &Self) -> Self {{ *self / *other }} }}
impl Neg for {t} {{ fn neg(&self) -> Self {{ -*self }} }}
impl Summable[{t}] for {t} {{ fn zero() -> {t} {{ 0.0 }}  fn add_to(self, acc: {t}) -> {t} {{ acc + self }} }}""")
import itertools
for n in (2,3,4):
    L="ABCD"[:n]
    ty="("+", ".join(L)+")"
    g=lambda b:", ".join(f"{x}: {b}" for x in L)
    sh="; ".join((f'out.push(", "); ' if i else "")+f"self.{i}.debug(out)" for i in range(n))
    o.append(f"""
impl[{g('Show')}] Show for {ty} {{ fn show(&self, out: &mut String) {{ out.push("("); {sh}; out.push(")") }} }}
impl[{g('Eq')}] Eq for {ty} {{ fn eq(&self, other: &Self) -> Bool {{ {" and ".join(f"self.{i}.eq(&other.{i})" for i in range(n))} }} }}
impl[{g('Ord')}] Ord for {ty} {{
    fn cmp(&self, other: &Self) -> Int {{
        {"; ".join(f"let c{i} = self.{i}.cmp(&other.{i}); if c{i} != 0 {{ return c{i} }}" for i in range(n))}
        0
    }}
}}
impl[{g('Hash')}] Hash for {ty} {{ fn hash(&self) -> U64 {{ {"hash_mix("*(n)}7{"".join(f", self.{i}.hash())" for i in range(n))} }} }}
impl[{g('Clone')}] Clone for {ty} {{ fn clone(&self) -> Self {{ ({", ".join(f"self.{i}.clone()" for i in range(n))}) }} }}
impl[{g('Default')}] Default for {ty} {{ fn default() -> Self {{ ({", ".join("Default.default()" for i in range(n))}) }} }}""")
import os,sys
d=os.path.dirname(os.path.abspath(__file__))
open(d+"/prelude.yal","w").write(open(d+"/prelude.base.yal").read()+"\n".join(o)+"\n")
