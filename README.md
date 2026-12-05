# Deus ex Machina RS

![Retro](https://img.shields.io/badge/Retro-diskmagy_1994--1997-8B5A2B?style=for-the-badge&logo=retroarch&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white)
![Vulkan](https://img.shields.io/badge/Vulkan-AC162C?style=for-the-badge&logo=vulkan&logoColor=white)
![WebAssembly](https://img.shields.io/badge/WebAssembly-654FF0?style=for-the-badge&logo=webassembly&logoColor=white)
![Web Components](https://img.shields.io/badge/Web_Components-29ABE2?style=for-the-badge&logo=webcomponentsdotorg&logoColor=white)
![Linux](https://img.shields.io/badge/Linux-FCC624?style=for-the-badge&logo=linux&logoColor=black)
![AppImage](https://img.shields.io/badge/AppImage-4D6A84?style=for-the-badge&logo=linux&logoColor=white)
![Licence GPL-3.0](https://img.shields.io/badge/Licence-GPL--3.0-blue?style=for-the-badge)

Webová verze enginu **Deus ex Machina** pro prohlížení diskmagu **Pařeniště** (1994-1997):
komponenta, kterou jde jednoduše vložit do vlastní stránky, volitelně pak nativní prohlížečka i
pro linuxový desktop. Je to reimplementace originálního enginu Deus ex Machina, jehož autorem je
Štěpán Hrbek, a přehrávačů prvních čísel v jazyce Rust. Stránky vypadají a chovají se jako
originál (sazba, nadpisy, obrázky, palety, scroll, kurzor), běží ale moderně: plynule v rytmu
monitoru, v jakémkoli rozlišení a na širokoúhlých monitorech, v prohlížeči i na desktopu.

Je to **retro projekt**: nejde o engine pro nové moderní projekty, ale o pohodlné zpřístupnění
starých diskmagů vydávaných před desítkami let. Původní prohlížečka běžela jen pod DOSem, a to
dnes bez emulátoru a znalostí z té doby zkrátka dostatečně přístupné není.

**Demo:** [ukázka vložení do stránky archivu oldgames.sk](https://douby.cz/experimenty/deus-ex-machina-rs/oldgames-sk-preview/)
(náhled integrace na stránce čísla Pařeniště 3, záložka "DM prohlížeč").

Prohlížeč vznikl reverzní analýzou datových souborů DM a původních přehrávačů a porovnáváním
po pixelech: každá stránka se vykreslila originálním vykreslovačem (v emulaci) i novým v Rustu
a rozdíly se odstraňovaly s cílem dosáhnout co nejvyšší shody. Shodu hlídají i automatické testy
(otisky všech stránek).

**Stav:** prohlížeč je zatím po pixelech otestovaný na prvních čtyřech číslech Pařeniště (1-4).
Vývoj a testování na dalších číslech pokračuje.

Zvuky jsou původní: kliknutí na odkaz, návrat, náraz stránky na okraj a další přehrává aplikace
přímo ze souborů Machiny a čísel (webová verze zatím zvuk nemá).

Proti originálu přidává:
- **běžný scrolling kolečkem a touchpadem** (u touchpadu s doběhem), navíc k původnímu
  scrollingu najetím kurzoru k hornímu nebo dolnímu okraji, který zůstává; obojí funguje
  společně (při kolečku se okrajové zóny na chvíli stáhnou a pak plynule vrátí),
- **animované přechody mezi stránkami** (pozadí odjede do strany a prolne se s novým, obsah
  se prolne průhledností),
- **paralaxní scrolling pozadí** za článkem (pozadí se posouvá pomaleji než text). Pohyb
  pozadí proti textu pomáhá oko oddělit obě vrstvy, což zlepšuje čitelnost na stránkách,
  kde text a pozadí mají jen malý kontrast,
- **zvětšení obrázku** kliknutím: obrázek se animovaně roztáhne přes celou obrazovku (se
  zachovanými proporcemi, zbytek ztmavne do černa); zpět kliknutím, pravým tlačítkem, swipem
  nebo klávesou zpět (Esc, Backspace, Alt+šipka vlevo),
- **libovolnou velikost okna** a širokoúhlé monitory: písmo ani obrázky se nedeformují, místo
  černých pruhů je vidět víc stránky.

Přechody a paralaxa jdou vypnout (na Linuxu v menu F1, na webu atributem `efekty`).

Celé je to napsané v **Rustu**. Jedno jádro (formáty dat, sazba stránek, scroll, palety,
efekty) slouží oběma verzím:
- **web:** jádro přeložené do **WebAssembly**, snímek se skládá ve WASM a kreslí do HTML plátna
  (canvas); kreslení přes WebGPU je v plánu,
- **Linux:** nativní aplikace, snímek skládá grafická karta přes **Vulkan** (knihovna wgpu),
  bez Vulkanu kreslí procesor.

Data čísel nejsou součástí projektu. Prohlížeč je načítá ze souborů, které má k dispozici
ten, kdo ho nasazuje (například archiv starých časopisů).

## Nasazení na vlastním webu

Prohlížeč je samostatná komponenta stránky (Web Component). Nepotřebuje žádný framework ani
serverový kód: stačí nahrát tři statické soubory, data čísla a do stránky vložit dva řádky.

### 1. Stáhnout balíček
Z [Releases](../../releases) stáhněte `deus-ex-machina-web.zip`. Obsahuje:
- `deus-ex-machina.js` (komponenta),
- `pkg/deus_ex_machina_web.js` a `pkg/deus_ex_machina_web_bg.wasm` (prohlížeč, 1,6 MB),
- `NAVOD.md` (podrobný návod).

### 2. Nahrát na server
Soubory nahrajte se zachovanou strukturou (komponenta hledá `pkg/` vedle sebe) a k nim data
čísel, která máte k dispozici. Například:

```
/deus-ex-machina/deus-ex-machina.js
/deus-ex-machina/pkg/deus_ex_machina_web.js
/deus-ex-machina/pkg/deus_ex_machina_web_bg.wasm
/data/pareniste/PAR03/PARENI03.EXE
/data/pareniste/PAR03/PARENI03.DAT
```

Požadavky na server: jen statické soubory; `.wasm` se musí posílat jako `application/wasm`
(Apache, nginx i běžné hostingy to dělají). Komponenta a data by měly být na stejné doméně,
jinak musí server dat povolit CORS.

### 3. Vložit do stránky
```html
<script type="module" src="/deus-ex-machina/deus-ex-machina.js?v=0.4.7"></script>

<deus-ex-machina src="/data/pareniste/PAR03/PARENI03.EXE"></deus-ex-machina>
```

`?v=0.4.7` je číslo nasazené verze (cache buster): při nasazení nové verze ho změňte, aby
prohlížeče návštěvníků nepoužily starou verzi z cache. Komponenta si stejně označí i svůj WASM.

`src` je cesta k EXE souboru čísla (u čísel 1-4 `PARENI0x.EXE`, vedle něj případně `.DAT`).
Komponenta se zobrazí na tom místě stránky. Tlačítkem "Celá obrazovka" vpravo nahoře jde přes celou obrazovku,
zpět tlačítkem nebo klávesou Esc.

### Atributy
| Atribut | Význam |
|---|---|
| `src` | cesta k EXE čísla (povinné); změna atributu otevře jiné číslo |
| `dat` | cesta k `.DAT` (nepovinné; jinak se zkusí stejné jméno s příponou `.DAT`) |
| `efekty` | `vyp` = bez paralaxy a animovaných přechodů (výchozí zapnuto) |
| `celaobrazovka` | `vyp` = skrýt tlačítko celé obrazovky |

Ovládání: myš (odkazy, pravé tlačítko zpět), kolečko a touchpad, šipky; krok zpět i klávesou
Esc, Backspace nebo Alt+šipka vlevo (na celé obrazovce si Esc bere prohlížeč); na mobilu klepnutí
= klik, tah prstem nahoru a dolů = scroll, swipe vlevo i vpravo = krok zpět.

Velikost: výchozí šířka 100 % a poměr 4:3, jinak podle CSS. Obraz vždy vyplní celou plochu
prvku. Komponenta posílá události `stranka` (jméno nové stránky) a `chyba`.

Vlastní ovládání mimo komponentu, například přepínač efektů:
```html
<label><input type="checkbox" checked
  onchange="document.querySelector('deus-ex-machina').setAttribute('efekty', this.checked ? 'zap' : 'vyp')">
  Paralaxa a animované přechody</label>
```

### Vyzkoušení na vlastním počítači
Prohlížeč WASM nenačte ze souboru otevřeného přímo z disku (`file://`), potřebuje web server.
Stačí jakýkoli lokální, například ve složce s rozbaleným balíčkem a daty:

```bash
python3 -m http.server 8000 --bind 127.0.0.1
# a v prohlížeči http://127.0.0.1:8000/vase-stranka.html
```

Ověřeno v Chrome. Komponenta používá jen běžné funkce prohlížečů (WebAssembly, Web Components,
canvas, Fullscreen API), které mají i aktuální Firefox, Edge a Safari.

## Aplikace pro Linux (AppImage)

Z [Releases](../../releases) stáhněte `Pareniste-x86_64.AppImage`. Je to jeden soubor bez
instalace, běží na běžných distribucích (Ubuntu, Debian, Fedora, Arch, ...).

```bash
chmod +x Pareniste-x86_64.AppImage
./Pareniste-x86_64.AppImage /cesta/k/cislum
```

Bez argumentu hledá čísla v aktuální složce. Najde čísla 1-4 (`PARENI0x.EXE`, rozbalená
z archivů) a otevře obrazovku s jejich výběrem.

- Kreslí přes Vulkan, bez něj procesorem. Wayland i X11, zvuk přes ALSA / PipeWire.
- Celá obrazovka: F11 nebo Alt+Enter (případně zkratka správce oken).
- F1 otevře menu (MiniHelp): celá obrazovka, paralaxa a animované přechody, výběr čísla.
- Krok zpět: pravé tlačítko, Esc, Backspace nebo Alt+šipka vlevo.
- Myš: odkazy, pravé tlačítko zpět; scroll kolečkem, touchpadem, šipkami nebo kurzorem
  u horního a dolního okraje jako v originále.

Pokud AppImage hlásí chybu FUSE, doinstalujte `libfuse2` (na Ubuntu 24.04 balíček `libfuse2t64`),
nebo použijte `pareniste-linux-x86_64.tar.gz` z Releases: rozbalit a spustit `pareniste`.

Do menu aplikací ho přidá například [Gear Lever](https://flathub.org/apps/it.mijorus.gearlever)
nebo AppImageLauncher.

## Sestavení ze zdrojových kódů

Potřeba je Rust (stable) a pro Linuxovou aplikaci knihovny ALSA, Wayland a xkbcommon
(na Debianu a Ubuntu `libasound2-dev libwayland-dev libxkbcommon-dev pkg-config`).

```bash
# Linuxová aplikace
cargo build --release -p pareniste
./target/release/pareniste /cesta/k/cislum

# webový balíček (potřebuje wasm-bindgen-cli 0.2.130 a wasm-opt z binaryen)
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130
tools/web.sh --jen          # výstup v target/web, balíček target/web/deus-ex-machina-web.zip
tools/web.sh                # navíc spustí lokální server na http://127.0.0.1:8094/target/web/

# testy (s daty čísel v CISLA_PARENISTE/rozbalene ověří i vzhled všech stránek)
cargo test --release
```

## Struktura

| Složka | Obsah |
|---|---|
| `crates/machina-core` | jádro bez grafiky a souborů: formáty, sazba stránek, scroll, palety, efekty a celý prohlížeč čísla (navigace, přechody, zvuky, skládání snímku); společné pro web i Linux |
| `crates/machina-present` | kreslení snímku na grafické kartě (Vulkan) |
| `crates/pareniste` | aplikace pro Linux |
| `crates/deus-ex-machina-web` | prohlížeč pro web (WASM) a komponenta `deus-ex-machina.js` |
| `docs` | architektura, vývoj enginu mezi čísly, návod ke komponentě |

## Verze

Do verze 1.0 udává číslo verze, do kterého čísla Pařeniště je prohlížeč po pixelech otestovaný:
**0.4.x** = čísla 1-4, 0.5.x = do čísla 5 a tak dál. Třetí číslo jsou opravy a vylepšení
bez nového čísla diskmagu.

## Licence

GNU GPL verze 3 nebo novější (GPL-3.0-or-later), plný text v [`LICENSE`](LICENSE).

Systémový archiv Machiny `data/dm.dm` (písma, kurzor, zvuky) pochází beze změny ze zdrojových
kódů enginu Deus ex Machina, které autor Štěpán Hrbek zveřejnil pod GPL-3:
[github.com/StepanHrbek/Machina](https://github.com/StepanHrbek/Machina). Viz `data/README.md`.
