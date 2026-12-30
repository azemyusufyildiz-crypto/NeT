# prelude.nt içindeki tamsayı/float uygulamalarını üretir (tekrarı elle yazmamak için).
ints=["Int","I8","I16","I32","Byte","U16","U32","U64"]
o=["\n// ---- Bu noktadan sonrası std/prelude.py ile üretilir ----\n"]
R={"Int":(-2**63,2**63-1),"I8":(-128,127),"I16":(-2**15,2**15-1),"I32":(-2**31,2**31-1),"Byte":(0,255),"U16":(0,2**16-1),"U32":(0,2**32-1),"U64":(0,2**64-1)}
def ops(t, l):
    return "".join(f"\n{t}: {n}\n    {n.lower()}(self, other: &Self) -> Self = *self {c} *other" for n, c in l)
for t in ints:
    lo,hi=R[t]; s=lo<0
    show = "int_show(*self as Int, out)" if t!="U64" else "uint_show(*self, out)"
    absf=f"""    /// Mutlak değer.
    pub abs(move self) -> {t} = if self < 0: -self else self
    /// İşaret: -1, 0 ya da 1.
    pub sign(move self) -> {t} = if self < 0: -1 else if self > 0: 1 else 0
""" if s else ""
    o.append(f"""
{t}
    pub min_value() -> {t} = {lo}
    pub max_value() -> {t} = {hi}
{absf}    pub min(move self, other: {t}) -> {t} = if other < self: other else self
    pub max(move self, other: {t}) -> {t} = if other > self: other else self
    pub clamp(move self, low, high: {t}) -> {t} = self.max(low).min(high)
    /// Tamsayı üs alma; taşarsa panikler (release'te sarar).
    pub pow(move self, exp: Int) -> {t}
        var r: {t} = 1
        var b = self
        var e = exp
        while e > 0
            if e & 1 == 1: r *= b
            e >>= 1
            if e > 0: b *= b
        r
    /// Taşma olursa None döner.
    pub checked_add(move self, other: {t}) -> {t}? = if add_overflows(self, other): None else Some(wrapping_add(self, other))
    pub checked_sub(move self, other: {t}) -> {t}? = if sub_overflows(self, other): None else Some(wrapping_sub(self, other))
    pub checked_mul(move self, other: {t}) -> {t}? = if mul_overflows(self, other): None else Some(wrapping_mul(self, other))
    pub wrapping_add(move self, other: {t}) -> {t} = wrapping_add(self, other)
    pub wrapping_sub(move self, other: {t}) -> {t} = wrapping_sub(self, other)
    pub wrapping_mul(move self, other: {t}) -> {t} = wrapping_mul(self, other)
    pub to_string(move self) -> String = to_string(&self)

{t}: Show
    show(self, out: ~String) = {show}
{t}: Eq
    eq(self, other: &Self) -> Bool = *self == *other
{t}: Ord
    cmp(self, other: &Self) -> Int = if *self < *other: -1 else if *self > *other: 1 else 0
{t}: Hash
    hash(self) -> U64 = hash_mix(0, *self as U64)
{t}: Clone
    clone(self) -> Self = *self
{t}: Default
    default() -> Self = 0{ops(t, [("Add","+"),("Sub","-"),("Mul","*"),("Div","/"),("Rem","%")])}
{t}: Summable[{t}]
    zero() -> {t} = 0
    add_to(move self, acc: {t}) -> {t} = acc + self""")
    o.append("" if not s else f"{t}: Neg\n    neg(self) -> Self = -*self")
for t in ["Float","F32"]:
    o.append(f"""
{t}: Show
    show(self, out: ~String) = float_show(*self as Float, -1, out)
{t}: Eq
    eq(self, other: &Self) -> Bool = *self == *other
/// NaN tüm sayılardan büyük sayılır; böylece sıralama her zaman tanımlıdır.
{t}: Ord
    cmp(self, other: &Self) -> Int
        if *self < *other
            -1
        else if *self > *other
            1
        else if *self == *other
            0
        else
            (*self != *self) as Int - (*other != *other) as Int
{t}: Clone
    clone(self) -> Self = *self
{t}: Default
    default() -> Self = 0.0{ops(t, [("Add","+"),("Sub","-"),("Mul","*"),("Div","/")])}
{t}: Neg
    neg(self) -> Self = -*self
{t}: Summable[{t}]
    zero() -> {t} = 0.0
    add_to(move self, acc: {t}) -> {t} = acc + self""")
for n in (2,3,4):
    L="ABCD"[:n]
    ty="("+", ".join(L)+")"
    g=lambda b:"["+", ".join(f"{x}: {b}" for x in L)+"] "+ty+": "+b
    sh="\n        ".join((f'out.push(", ")\n        ' if i else "")+f".{i}.debug(out)" for i in range(n))
    cm="\n        ".join(f"c{i} := .{i}.cmp(&other.{i})\n        if c{i} != 0: return c{i}" for i in range(n))
    o.append(f"""
{g('Show')}
    show(self, out: ~String)
        out.push("(")
        {sh}
        out.push(")")
{g('Eq')}
    eq(self, other: &Self) -> Bool = {" and ".join(f".{i}.eq(&other.{i})" for i in range(n))}
{g('Ord')}
    cmp(self, other: &Self) -> Int
        {cm}
        0
{g('Hash')}
    hash(self) -> U64 = {"hash_mix("*n}7{"".join(f", .{i}.hash())" for i in range(n))}
{g('Clone')}
    clone(self) -> Self = ({", ".join(f".{i}.clone()" for i in range(n))})
{g('Default')}
    default() -> Self = ({", ".join("Default.default()" for i in range(n))})""")
import os
d=os.path.dirname(os.path.abspath(__file__))
import re
t=open(d+"/prelude.base.nt").read()+"\n".join(o)+"\n"
open(d+"/prelude.nt","w").write(re.sub(r"\n{3,}","\n\n",t))
