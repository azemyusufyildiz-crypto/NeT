<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/logo/net-yazi-koyu.svg">
    <img src="docs/logo/net-yazi-acik.svg" alt="NeT" width="420">
  </picture>
</p>

<p align="center"><b>Aiming for Rust's memory safety and C++'s speed, with less syntax.</b></p>

<p align="center">
  <b>English</b> · <a href="README.tr.md">Türkçe</a>
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> ·
  <a href="#language-tour">Language tour</a> ·
  <a href="#performance">Performance</a> ·
  <a href="#limits">Limits</a>
</p>

---

**NeT** is a general-purpose programming language that compiles to native machine code. It has no garbage collector. It catches memory errors and data races at compile time, before the program runs.

```net
use std.thread

type Job(name: String, time: Int): Show

jobs = [Job(name: "test", time: 30), Job(name: "build", time: 12)]
jobs.sort_by_key(j => j.time)
for j in jobs: print("{j.name}: {j.time} s")

total = jobs.par_iter().map(j => j.time).sum()  // on all cores
print("total {total} s")
```
```output
build: 12 s
test: 30 s
total 42 s
```

> [!WARNING]
> NeT is experimental (version 0.1). So far it has only been run on Android/Termux (aarch64). Do not use it in production. What is missing is listed [below](#limits).

> [!NOTE]
> NeT is not related to Microsoft .NET.

## Why NeT?

| | |
|---|---|
| **Safe** | Use after free, double free and data races do not compile. Array bounds are checked at run time. |
| **Fast** | Compiled to machine code with LLVM. No garbage collector, no virtual machine. |
| **Simple** | No lifetime marks (`'a`), braces, semicolons, `fn` or `let`; blocks use indentation. |
| **Clear messages** | Compiler messages in English or Turkish, following the system language (`NET_LANG=en` / `tr`). |
| **One tool** | Compiler, formatter, tests, package manager and language server in a single `net` command. |

## Quick start

On **Termux (aarch64)** a prebuilt package is ready; only **clang** is needed:

```sh
pkg install clang
curl -fsSL https://raw.githubusercontent.com/azemyusufyildiz-crypto/NeT/main/get.sh | sh
```

Elsewhere, build from source. This needs **Rust** for the compiler and **clang** for your programs.

```sh
# Termux:          pkg install rust clang git
# Debian/Ubuntu:   sudo apt install clang git   (for Rust: https://rustup.rs)

git clone https://github.com/azemyusufyildiz-crypto/NeT.git
cd NeT
./install.sh
```

First program:

```sh
echo 'print("Hello, World!")' > hello.nt
net run hello.nt
```

First package:

```sh
net new app
cd app
net run
net test
```

To try it without installing, run `cargo build --release` and then `./target/release/net run examples/merhaba.nt`.

## Language tour

### Variables and text

The first `x = 5` creates the variable, later ones change it. Use `x := 5` for a value that must never change. Types are inferred but checked before the program runs, so a variable cannot change type. A small program needs no `main`: code outside functions runs from top to bottom.

```net
name = "Ada"
score = 10
score += 5
ratio: Float = 2.0 / 3.0
print("{name}: {score}, ratio {ratio:.2}")
```
```output
Ada: 15, ratio 0.67
```

### Functions and conditions

The last expression is the return value. `if` and `when` produce values too.

```net
grade(score: Int) -> String = when score
    90..=100 -> "A"
    70..=89 -> "B"
    _ -> "C"

for s in [95, 72, 40]: print("{s} -> {grade(s)}")
```
```output
95 -> A
72 -> B
40 -> C
```

### Lists, maps and records

```net
type Person(name: String, age: Int): Show

people = [Person("Ada", 36), Person("Alan", 41)]
people.push(Person("Grace", 85))
people.sort_by_key(p => p.age)
print(people.len(), people[0])

stock = ["apple": 5, "pear": 2]
stock["cherry"] = 9
stock["apple"] += 1
for (name, n) in &stock: print(name, n)
```
```output
3 Person(name: "Ada", age: 36)
apple 6
pear 2
cherry 9
```

### Types and traits

Variants can carry data. If `when` forgets a case, the program does not compile.

```net
trait Area
    area(self) -> Float

type Shape
    Circle(r: Float)
    Rect(w: Float, h: Float)

Shape: Area
    area(self) -> Float = when self
        Circle(r) -> 3.14159 * r * r
        Rect(w, h) -> w * h

total[T: Area](l: &List[T]) -> Float = l.iter().map(s => s.area()).sum()

l = [Shape.Circle(1.0), Shape.Rect(2.0, 3.0)]
print("{total(l):.2}")
```
```output
9.14
```

### Error handling

There are no exceptions. `T?` means "there may be no value", `T!` means "this may fail". You return the plain value; `Ok(...)` and `Some(...)` are added for you. `?` passes the error to the caller.

```net
parse(s: &String) -> Int! = s.trim().to_int().ok_or("not a number: '{s}'")

add(text: &String) -> Int!
    t = 0
    for p in text.split("+"): t += parse(p)?
    t

print(add("1 + 2 + 3"))
print(add("1 + x"))
```
```output
Ok(6)
Err(not a number: ' x')
```

### Ownership

Every value has one owner, but most of the time you do not have to think about it. A function that only reads a value borrows it; if two owners are really needed, the compiler makes a copy. Memory is freed when the owner goes out of scope. `&x` shows the value as it was when borrowed, even if `x` changes later. `net check --copies` lists every hidden copy, and the compiler warns by itself about large copies inside loops. `net fmt` marks calls that change a value as `f(~x)`.

```net
size(l: List[Int]) -> Int = l.len()  // only reads: borrows
add(l: ~List[Int]) = l.push(4)  // changes it

l = [1, 2, 3]
print(size(l))
old = l  // copy
add(l)
print("{old} {l}")
```
```output
3
[1, 2, 3] [1, 2, 3, 4]
```

Resources such as files, connections and locks are never copied. Using one after giving it away is a compile error:

```net-error E0401
use std.net.Connection

close(c: Connection) = ()

c := Connection.open("example.com", 80)?
close(c)
close(c)
```

### Parallelism

Threads inside `thread.scope` can borrow the surrounding data without copying it:

```net
use std.thread

l = [5, 3, 8, 1, 9, 2]
thread.scope(s =>
    (a, b) := (~l[0..6]).split_at_mut(3)
    s.spawn(() => a.sort())
    s.spawn(() => b.sort()))
print(l)
```
```output
[3, 5, 8, 1, 2, 9]
```

If two threads try to change the same variable, the program does not compile:

```net-error E0403
use std.thread

var counter = 0
thread.scope(s =>
    s.spawn(() => counter += 1)
    s.spawn(() => counter += 1))
```

### Async

```net
use std.task

async cook(name: String, time: Int) -> String
    await task.sleep(time)
    "{name} ready"

// Waits for both together, not one after the other.
print(await task.all([cook("tea", 30), cook("egg", 10)]))
```
```output
["tea ready", "egg ready"]
```

### Calling C

```net
extern abs(x: I32) -> I32

print(unsafe: abs(-7))
```
```output
7
```

## Error messages

The compiler says what is wrong, where, and often how to fix it:

```text
error[E0207]: 'counter' cannot be modified
  --> two.nt:3:5
   3 |     counter += 1
     |     ^^^^^^^
   2 |     counter := 0
     |     ------- defined as immutable here
  = help: to make it mutable, use `=` instead of `:=` or write `var counter`
```

## Standard library

| Module | Contents |
|---|---|
| *(always available)* | `print`, `String`, `List`, `Map`, `Set`, `Option`, `Result`, `Box`, `Shared`, iterators |
| `std.fs` | files and directories |
| `std.json` | reading and writing JSON |
| `std.net` | TCP (blocking and async), HTTP/HTTPS client |
| `std.regex` | regular expressions (linear time) |
| `std.thread` | threads, `scope`, `par_iter`, `Mutex`, channels, `Atomic` |
| `std.task` | async tasks, timeouts, background work |
| `std.time` | dates, times, stopwatch |
| `std.math`, `std.random` | math and random numbers |
| `std.os` | arguments, environment variables, running processes |
| `std.mem` | low-level memory |

## Tools

| Command | What it does |
|---|---|
| `net run [file]` | compiles and runs |
| `net build --release` | produces an optimized executable |
| `net build --wasm` | produces a WebAssembly module |
| `net check` | only checks |
| `net analyze` | shows copies, allocations in loops and virtual calls line by line, and lists functions that never allocate (`--json` for tools) |
| `net test [filter]` | runs `test "..."` blocks |
| `net fmt` | formats code |
| `net new`, `add`, `remove`, `update` | packages and dependencies (path or git) |
| `net doc` | generates docs from `///` comments |
| `net lsp` | language server for editors |

## Performance

NeT and Rust programs doing the same work, median of 11 runs with the fastest and slowest run in parentheses, in milliseconds (lower is better):

| Workload | NeT | Rust | NeT / Rust |
|---|---:|---:|---:|
| tree (many small allocations) | 26 (26–27) | 176 (175–193) | 0.15 |
| string (table with string keys) | 16 (16–16) | 46 (46–47) | 0.35 |
| dyn (calls through a trait object) | 23 (22–24) | 59 (59–61) | 0.39 |
| text (building and splitting text) | 20 (20–21) | 26 (25–27) | 0.77 |
| map (hash table) | 99 (92–109) | 117 (107–125) | 0.85 |
| nbody (floating point) | 126 (123–137) | 143 (140–151) | 0.88 |
| bfs (grid search) | 32 (32–33) | 32 (31–32) | 1.00 |
| collatz (integer loop) | 100 (99–101) | 100 (100–102) | 1.00 |
| fib (recursion) | 93 (83–106) | 93 (87–104) | 1.00 |
| hash (bit operations) | 78 (77–78) | 78 (78–78) | 1.00 |
| mandel (fractal, floating point) | 38 (38–38) | 38 (38–38) | 1.00 |
| queens (backtracking with bits) | 5 (5–5) | 5 (5–5) | 1.00 |
| sieve (prime sieve) | 71 (70–72) | 71 (70–73) | 1.00 |
| sort (1 million numbers) | 30 (27–59) | 29 (27–55) | 1.03 |
| matmul (matrix multiplication) | 12 (12–12) | 11 (11–12) | 1.09 |
| edit (text difference) | 10 (9–11) | 9 (9–9) | 1.11 |

`sort` was measured in a later, noisier run after its rewrite; a detailed comparison over 6 data shapes and 6 sizes is in [docs/siralama.md](docs/siralama.md) (Turkish).

**Why `tree`, `string` and `dyn` are so far ahead:** NeT programs ship their own allocator for small objects, while Rust uses the system one by default, and Android's is slow. With a fast allocator in the Rust programs, or with `NET_ALLOC=system` in NeT, most of that gap closes. It is not a sign that the generated code is better.

JSON, 11 MB with 200,000 objects, median of 11 alternating runs (`bench/json/calistir.sh`, second pass in the same process, so all three are warmed up):

| | Parse (ms) | Write (ms) |
|---|---:|---:|
| NeT | 43 (41–45) | 53 (49–55) |
| Node 24 | 117 (98–128) | 53 (50–59) |
| Python 3.14 | 186 (177–191) | 186 (174–191) |

Measured on a phone (aarch64, Termux), with Rust compiled at `-C opt-level=2`. One uncounted warm-up round comes first, and the language that runs first alternates every round. The phone was not idle, so small differences mean little; look at the ratio rather than the milliseconds. `fib` is the least steady: five measurements gave ratios from 0.73 to 1.43. The difference in the table workloads may come from the choice of hash function; Rust's default is more resistant to attacks. To repeat this measurement: `./bench/calistir.sh 11` (7 rounds if no number is given)

## Safety

- **225 invalid programs** are tested one by one in the checker's strict mode (`NET_KATI=1`) and must all be rejected; 120 of them try to get around the ownership rules. In normal mode the compiler accepts 36 of those by making a copy, and those are run under AddressSanitizer.
- Valid programs are also run under **AddressSanitizer**.
- The guarantee has **not been formally proven**, and NeT has not been tested with ThreadSanitizer yet.

## How it works

```text
source (.nt)
  -> lexer, parser            AST
  -> resolve, check           names and types (HIR)
  -> exhaust, lower           pattern checks, MIR
  -> own                      resolves ownership: borrow or copy
  -> borrowck                 ownership and borrow checking
  -> codegen                  LLVM IR
       -> clang               executable
       -> wasm                WebAssembly (no LLVM needed)
```

The main compiler is written in Rust and uses no external crates. Its core has also been written in NeT (`derleyici/`): it compiles itself and produces byte-for-byte the same LLVM IR as the Rust version. The standard library is written in NeT.

## Limits

- Windows and macOS are not supported. A CI definition for Linux exists but has not been run yet.
- There is no central package registry. HTTPS needs OpenSSL (`libssl`) on the machine that runs the program.
- There are no const generics or `where` clauses.
- The async executor is single-threaded and not suited to tens of thousands of simultaneous connections.
- The book, the API reference and the comments in the source code are only in Turkish for now.
- The language may change until version 1.0.

## Development

```sh
cargo build --release
cargo test --release      # all tests, including the examples in this README
./bench/calistir.sh       # comparison with Rust
```

When reporting a bug, include the smallest example, the output of `net version` and your operating system.

More documentation (in Turkish): [book](docs/kitapcik/README.md) · [API reference](docs/kitapcik/22-api-referansi.md) · [language specification](docs/dil-belirtimi.md) · [architecture](docs/mimari.md) · [safety notes](docs/guvenlik.md) · [status](docs/durum.md)

## Built with AI, checked by tests

NeT is developed with [Claude Code](https://claude.com/claude-code), Anthropic's coding assistant. The project owner decides the direction, the syntax and the priorities; most of the code, tests and documentation is written by Claude.

Please judge it by what you can check, not by who typed it:

- The compiler compiles itself. The Rust version and the NeT version must produce byte-for-byte identical LLVM IR.
- 225 invalid programs must be rejected, and valid ones also run under AddressSanitizer.
- Benchmarks are in the repository and can be repeated. Results where NeT is slower than Rust are published too, for example in the [sorting report](docs/siralama.md) (Turkish).
- Bugs we find, including memory-safety ones, are written down in the [release notes](https://github.com/azemyusufyildiz-crypto/NeT/releases) and the [safety notes](docs/guvenlik.md) (Turkish).

It is still a young project: no independent expert has reviewed it, so do not use it for critical systems.

## License

[MIT](LICENSE)
