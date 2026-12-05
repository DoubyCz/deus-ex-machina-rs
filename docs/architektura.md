# Architektura: věrný diskmag s moderním během

Stav k 5. 12. 2026: **architektura je hotová a ověřená měřením.** Všechny body níže jsou
splněné, nebo po měření vědomě zamítnuté (s důvodem). Další práce (webová verze, číslo 5
a dál, hudba) je obsah a nové platformy, ne architektura: je v [`dalsi-etapy.md`](dalsi-etapy.md).

## Cíl

Číslo Pařeniště má vypadat a chovat se **přesně jako originál**: sazba, nadpisy, obrázky,
palety, scroll, kurzor a zvuky. U čísel 1-4 je cílem shoda s emulací originálu aspoň 99 %
po pixelech. Zároveň má aplikace **běžet moderně**: plynule v rytmu monitoru v jakémkoli
rozlišení a bez zbytečné zátěže procesoru, na Linuxu (Wayland) a později v prohlížeči.
**Jen Linux a web**: Windows ani macOS se neplánují, žádné D3D ani Metal.

Hlavní pravidlo: **co je vidět, rozhoduje originál, ale jak se to spočítá, rozhodujeme my.**
Výsledné pixely se nesmí změnit ani o bod, pokud to originál nedělá. Cesta k nim (GPU,
datové struktury) může být libovolně moderní.

## Plynulost jako pocta Machině

Deus ex Machina a Pařeniště vynikaly plynulostí pohybu: hardwarový scroll mode X, setrvačnost
a zóny u kraje obrazovky, na tehdejších strojích bez zaškubnutí. Rust verze to má překonat
dnešními prostředky. Cíle a co z nich je změřené (`pareniste --bench-scroll N`: N sekund
automatického scrollu dlouhé stránky č. 3, výpis každých 5 s):

| Cíl | Výsledek (notebook, 60 Hz, AMD Radeon 840M, Vulkan) |
|---|---|
| Ani jeden vynechaný ani zdvojený snímek | **0 zpožděných** z 301 za 5 s, interval 16,66 ms, p99 17,1 ms, max 17,3 ms |
| Pohyb po pixelech okna, ne po bodech původní obrazovky | interpolace mezi kroky logiky, desetinná poloha scrollu až do shaderu |
| Zanedbatelná zátěž CPU, při scrollu pod 1 ms na snímek | **0,15 ms** na snímek (GPU), záložní CPU cesta 1,0 ms |
| Krátká latence vstupu | touchpad se promítá hned (bez čekání na krok logiky), zvuk v aplikaci 1-2 ms; zpoždění výstupu (bluetooth 214 ms) vyrovnává zvuk nárazu puštěný dopředu |
| Měřit, ne odhadovat | `PARENISTE_FRAMESTATS=1`: průměr, 99. percentil, nejdelší a zpožděné snímky, práce CPU |

Frekvence nad 60 Hz se na tomto notebooku ověřit nedá; logika je na frekvenci monitoru
nezávislá (pevný takt 60,2 Hz + interpolace), ověření je v dalších etapách.

## Kde je čas (měřeno 5. 12. 2026)

| Činnost | Kdy | Cena |
|---|---|---|
| Sazba stránky (`par94page::render`) | jednou při otevření stránky | 1,6-2,4 ms (nejdelší `warcraft` č. 4) |
| Snímek: GPU (výřez stránky, textura pozadí, paleta, kurzor, stmívání ve shaderu) | každý snímek | 0,15 ms CPU (jen parametry a předání) |
| Snímek: záložní CPU cesta, rovnou ve velikosti okna | každý snímek | 1,0 ms (okno ~1024x768), 2,4 ms při 1920x1200 |
| Původní stav: snímek 360x464 + zvětšení podle časovače 14 ms | každý snímek | dvojité a vynechané snímky proti 60 Hz |

EMS paměť, mode X, roviny VGA a podobné věci v Rust verzi nejsou. Existují jen v emulátoru
originálu (`tools/par94emu.py`), který slouží jako měřítko pro porovnání.

## Vrstvy

```
┌──────────────────────────────────────────────────────────────┐
│ pareniste: okno (winit), vstup, zvuk (cpal), shell, prohlížeč   │  app.rs, present.rs, viewer/
├──────────────────────────────────────────────────────────────┤
│ machina-present: snímek na GPU (wgpu jen s Vulkanem, WGSL)     │  záloha: softbuffer na CPU
├──────────────────────────────────────────────────────────────┤
│ machina-core: formáty, sazba, scroll, palety (bez I/O, WASM)   │  deterministické, testované
└──────────────────────────────────────────────────────────────┘
```

- **machina-core:** žádná grafika, soubory ani vlákna. Vstup bajty, výstup data. Překládá se
  i pro `wasm32-unknown-unknown`.
  - `par94page/`: sazba (`page`, `profile`, `layout`, `text`, `heading`, `image`, `canvas`),
  - `par94tex`: textury a scroll (originál + kolečko, touchpad, náraz),
  - `par94fx`: efekty (paralaxa, prolínání, celočíselné polohy a míchání barev),
  - `viewer`: celý prohlížeč čísla, společný pro Linux i web: navigace (odkazy, historie,
    řada stránek, setup), přechody stránek, zvuky jako události, skládání snímku na CPU.
    Čas dostává zvenku v ms (`tick(now)`, `click(tlačítko, now)`), `dm.dm` jako bajty.
- **machina-present:** dostane stránku (RGBA, průhledné = pozadí), texturu pozadí v indexech,
  paletu a kurzor. Shader `shader.wgsl` složí snímek pro každý pixel okna stejně jako CPU cesta.
  Umí i vykreslit mimo obrazovku (`headless`, `render_offscreen`) pro test shody.
- **pareniste:**
  - `main.rs`: spuštění, argumenty, hledání čísel,
  - `app.rs`: stav aplikace, události, vstup,
  - `present.rs`: předání snímku přes GPU nebo CPU,
  - `viewer/`: prohlížeč čísla (`mod.rs` navigace a logika, `render.rs` kreslení a data pro GPU),
  - `framestats.rs`: měření snímků.

## Řešení (inovace)

### 1. Snímek skládá shader (Vulkan)
Na GPU je pět textur: stránka (RGBA), textura pozadí 256x256 v indexech palety, paleta
256x1, kurzor (8x16 u čísel, kurzor Machiny v shellu) a překryv (shell, nebo MiniHelp
s průhledným okolím nad stránkou). Každá se nahrává jen při změně (`present::GpuState`).
Vrstvy (`machina_present::Layer`): stránka; jen překryv (shell); stránka pod překryvem. Fragment shader pro každý pixel okna:
1. spočítá bod obrazovky a bod stránky z desetinné polohy scrollu,
2. vezme pixel stránky, a když je průhledný, index textury pozadí převede přes paletu,
3. přidá kurzor,
4. stmí stejnou celočíselnou aritmetikou jako CPU (`c * jas / 256`).

Každý snímek se posílá jen 64 bajtů parametrů, i v shellu a pod dialogem. `wgpu` je zúžené na Vulkan
(`default-features = false`, `vulkan`, `wgsl`). Prezentace FIFO s nejvýš jedním snímkem
ve frontě. Formát plochy je 8bitový `Bgra8Unorm` (`choose_format`): RADV nabízí před ním
`Rgba16Float`, který kompozitor čte jako lineární světlo, a obraz pak byl výrazně světlejší. Když Vulkan není (nebo `PARENISTE_CPU=1`), kreslí záložní CPU cesta.
**GPU a CPU dávají bit po bitu stejný obraz** (test `gpu_stejne_jako_cpu`, i při stmívání,
a `gpu_vsechny_stranky`: všech 196 stránek nahoře i posunutých). Bod obrazovky se v shaderu
počítá v celých číslech: dělení ve float smí být na GPU o pár bitů nepřesné a každý 60. řádek
okna 1280x1024 pak ukazoval pozadí o bod vedle.

Okno je neprůhledné a má třídu `pareniste`. Přes celou obrazovku (Super+F v Hyprlandu, F11,
Alt+Enter, MiniHelp F5 místo Machinovy "Volby rozlišení", `--fullscreen`) tak může kompozitor snímek poslat rovnou na displej (direct scanout):
procesor Hyprlandu při scrollu na polovinu, grafika 7 → 4-5 % (`dalsi-etapy.md`, bod 3).

### 1b. Libovolná velikost okna a širokoúhlé monitory
Měřítko určuje obrazovka 4:3 vepsaná do okna (360x464 bodů, písmo a obrázky se nedeformují),
obraz ale vyplní celé okno, v okně i přes celou obrazovku (`present::issue_viewport`):
- **široké okno:** obrazovka uprostřed, po stranách další část stránky (512 široká) a textura
  pozadí; kurzor i zóny scrollu fungují i v pásech,
- **vysoké okno:** výřez je vyšší než 464 bodů (`OldScroll::set_view_height`), vidět je víc
  řádků, dolní zóna je u spodního okraje okna a stránka dojede až na svůj konec,
- **shell:** logická velikost aspoň 640x480 se čtvercovými body a poměrem stran okna
  (`shell::size_for_window`); tlačítka mají velikost jako při 640x480, horní lišta jde přes
  celou šířku, vedle sebe se vejde víc čísel, fotografie v pozadí pokryje plochu bez deformace.
MiniHelp nad číslem zůstává na obrazovce 360x464 (nahoře uprostřed), nad shellem uprostřed.
Testy GPU = CPU pokrývají okna 1280x1024, 1920x1080, 800x1200 a 1366x768 (s MiniHelpem),
kurzor i v pásu vedle obrazovky.

### 1c. Paralaxní scrolling (výchozí zapnutý)
Společná položka MiniHelpu "Paralaxa a animované přechody" (F9, ukazuje stav; klávesa P v čísle
jako zkratka; na webu atribut `efekty`) zapne a vypne paralaxu i stránkové prolínání: textura pozadí jede jinou rychlostí než obsah
(nadpisy, text, linky, obrázky), ve výchozím nastavení poloviční; jinou rychlost nastaví
`PARENISTE_PARALAXA=k` (`1` = jako originál). Výchozí stav je zapnuto. Pozadí má vlastní polohu posunu (`PageFrame::bg_scroll`,
`Viewer::bg_scroll`), měřenou od počáteční polohy stránky, takže po otevření stránky je pozadí
stejné jako v originále. Vypnutá paralaxa dává obraz bit po bitu jako dřív; test `gpu_paralaxa`
ověřuje GPU = CPU i se zapnutou paralaxou. Cena za snímek žádná (jedna poloha navíc v parametrech).

### 1d. Stránkové prolínání (výchozí zapnuté, MiniHelp F9 spolu s paralaxou)
Místo stmívání do černa při přechodu na jinou stránku: textura pozadí odjede do strany
(vpřed doleva, zpět doprava) s vodorovným rozmazáním pohybu a prolne se s pozadím nové
stránky, které přijíždí z druhé strany. Obsah (nadpisy, text, linky, obrázky) se nehýbe, jen
průhledností mizí a objevuje se. Trvá přes zhasnutí i rozsvícení (2x 180 ms), pohyb se rozjede
a zpomalí (smoothstep), pozadí ujedou šířku okna, rozmazání = posun za snímek (nejvýš 48 bodů,
průměr 8 vzorků).
- Nová stránka se vysází hned na začátku přechodu (`Viewer::go`, ~2 ms), aby její pozadí
  mohlo přijíždět, a při přepnutí se už nesází znovu.
- Posun z prolínání se k poloze pozadí jen přičítá: scroll během příjezdu funguje normálně
  (obsah i pozadí s paralaxou).
- Na GPU druhá textura a paleta pozadí (vazby 6, 7), nahraje se jen při změně; parametry
  snímku 112 bajtů. Barvy se mísí celočíselně a polohy posunu jdou v pevné řádové čárce
  1/256 bodu (`machina_present::fixed_point`), takže GPU = CPU bit po bitu (test
  `gpu_prolinani`, okamžiky před přepnutím i po něm, vpřed i zpět, s paralaxou).
- Vypnuté prolínání: původní stmívání jako originál.

### 1e. Zvětšení obrázku
Sazba si pamatuje obdélníky obrázků (`Rendered::images`). Klik na obrázek (ne na odkaz)
spustí animaci (300 ms, smoothstep): obrázek se z místa na stránce zvětší přes celé okno se
zachovanými proporcemi, zbytek ztmavne do černa (`Viewer::zoom_frame`, `par94fx::ZoomFrame`).
Bere se přímo z vysázené stránky (nejbližší soused), takže vypadá přesně jako na stránce.
Zavření kliknutím, pravým tlačítkem, swipem nebo Esc, animace jde zpět z místa, kde právě je.
Pod zvětšením stránka stojí: klik na obrázek zastaví i rozjetý dojezd (setrvačnost, kolečko,
odraz), po zavření obrázku stránka zůstane, kde byla (test `zvetseni_zastavi_dojezd`). GPU = CPU bit po bitu (test `zvetseni_obrazku`).

### 2. Pevný takt logiky, plynulé zobrazení
Scroll počítá v taktu originálu 60,2 Hz (zóny, setrvačnost, kolečko, odraz), zobrazení jde
v rytmu monitoru a poloha se mezi kroky **interpoluje**. Nezpracovaný pohyb prstů na touchpadu
se do zobrazení přičítá hned. Snímky si říká kompozitor (Wayland frame callback přes
`pre_present_notify` + `request_redraw`), ne časovač.

### 3. Profil čísla místo podmínek na verzi
Rozdíly mezi přehrávači čísel jsou na jednom místě (`par94page::profile::EngineProfile`)
a pojmenované. Hodnoty se kde to jde čtou přímo z kódu přehrávače podle vzoru instrukcí
(šířky písma, zesvětlení pozadí). Chyby originálu, které opakujeme (čtení obrázků po kusech,
společná paleta obrázků), jsou samostatné pojmenované funkce (`image::chunk_rows`,
`image::shared_palette`).

### 4. Testy jako pojistka
- **Otisky stránek** (`cargo test`): všech 196 stránek čísel 1-4 se vysází a porovná s uloženými
  otisky (`crates/pareniste/src/otisky.txt`). Bez dat čísel se test přeskočí. Po záměrné
  změně vzhledu (ověřené proti emulaci): `OTISKY_ZAPSAT=1 cargo test -p pareniste otisky`.
- **GPU = CPU:** `gpu_stejne_jako_cpu` porovná snímek z Vulkanu a z CPU pixel po pixelu.
- **Shoda s originálem:** `tools/re/regen.sh` (emulace originálu) a `tools/re/all.sh` (skóre),
  výstupy v `target/porovnani` (nebo `PAR94_OUT`). Tabulka v `docs/vyvoj-enginu.md`.
- **Měření:** `--bench-scroll N`, `PARENISTE_FRAMESTATS=1`, jednorázové testy `snimek_cas`,
  `sazba_cas` a `latence` (`cargo test --release -p pareniste <jmeno> -- --ignored --nocapture`).

### 5. V klidu nic
Když se nic nehýbe, aplikace nekreslí a zvukový výstup spí: procesor i grafika v klidu stojí
(`--bench-idle N` změří snímky a procesor). Podrobnosti v `dalsi-etapy.md`, optimalizace 1.

### 6. Zvuk v rytmu obrazu
Mixer na `cpal` s pevným bufferem 256 vzorků. Výchozí buffer přes ALSA a PipeWire byl
4410 vzorků (100 ms) a kvantum PipeWire 1102 (25 ms); teď 118-256 vzorků a kvantum 64
(změřeno přes `pw-top`). To je ale jen část v aplikaci.

Zbytek cesty do ucha určuje výstup: reproduktory notebooku skoro nic, bluetooth sluchátka
(A2DP, kodek AAC) podle PipeWire 214 ms. To je slyšitelně pozdě (zvuk
zazní znatelně po nárazu). cpal tohle zpoždění nevidí (hlásí 0 ms), proto ho aplikace zjišťuje
z PipeWire (`wpctl inspect @DEFAULT_AUDIO_SINK@`, `pw-cli enum-params <uzel> Latency`) ve vlákně
na pozadí při startu a při každém probuzení výstupu. Ručně jde nastavit přes `PARENISTE_AUDIO_LATENCY_MS`.

**Zvuk nárazu se pouští dopředu.** Fyzika scrollu je deterministická, takže v každém kroku
logiky se na kopii scrollu se stejným vstupem spočítá několik kroků dopředu
(`OldScroll::crash_ahead`). Když předpověď ukáže náraz, zvuk se pustí o zpoždění výstupu
dřív, zmenšené o dobu, za kterou se náraz objeví na displeji (asi 33 ms: krok interpolace
a snímek ve frontě). U bluetooth je to 11 kroků. Skutečný náraz pak zvuk nepustí podruhé
(`CrashSync`). Náraz, který předpovědět nejde (tah prsty přímo do kraje, změna vstupu na
poslední chvíli), zazní hned jako dřív. Testy `naraz_dopredu`, `naraz_dopredu_sipkou`,
`predpoved_zrusena`.

## Postup (checklisty)

### Krok A: přehledný kód
- [x] `par94page` rozdělený na moduly `page`, `profile`, `layout`, `text`, `heading`, `image`, `canvas`
- [x] `EngineProfile`: rozdíly čísel na jednom místě místo `if version >= N`
- [x] Styl nadpisu jako typ `Shading` místo bajtů `0xFB`-`0xFF`, maska glyfů jako typ
- [x] Lámání a zarovnání jako čisté funkce `wrap` a `justified_gaps` s testy
- [x] Chyby originálu ve vlastních funkcích (`image::chunk_rows`, `image::shared_palette`)
- [x] `main.rs` rozdělený na `main.rs` (spuštění), `app.rs` (stav, události) a `present.rs`
      (předání snímku); prohlížeč na `viewer/mod.rs` (logika) a `viewer/render.rs` (kreslení)
- [x] Ověřeno: otisky všech stránek beze změny, testy, clippy bez varování, WASM build jádra

### Krok B: pojistky
- [x] Test otisků stránek v `cargo test`
- [x] Test shody GPU a CPU (vykreslení mimo obrazovku)
- [x] Porovnávací skripty `tools/re/` bez natvrdo zadaných cest (kořen podle skriptu,
      výstup `target/porovnani` nebo `PAR94_OUT`); starý `otisky.sh` nahradil test

### Krok C: barvy a palety na GPU (přehodnoceno)
Původní plán "celá stránka v indexech palety" jsem po rozboru změnil: text originálu má barevný
přechod nahoře a dole, který vzniká mícháním dvou barev, a převod na indexy by riskoval změnu
vzhledu, přitom GPU indexy stránky k ničemu nepotřebuje.
- [x] Textura pozadí na GPU v indexech palety (256x256 bajtů) + paleta stránky 256x1
- [x] Stránka jako RGBA s průhledností (průhledné = pozadí), nahrává se jen při změně
- [x] Porovnání s emulací po barvách s tolerancí převodu 6bit palety (`par94cmp2.py`)

### Krok D: GPU prezentace (`machina-present`, Vulkan přes wgpu)
- [x] Textury stránky, pozadí, palety a kurzoru, shader skládající snímek
- [x] Stmívání v shaderu stejnou aritmetikou jako CPU, kurzor jako textura
- [x] Shell a dialogy jako hotový snímek přes stejnou cestu; záloha na CPU (`softbuffer`)
- [x] Měření: práce CPU na snímek 1,0 ms (CPU) proti 0,15 ms (GPU), 0 zpožděných snímků
- [x] Zamítnuto: ostré zvětšení celými násobky. Obrazovka čísla 360x464 má na monitoru 4:3
      obdélníkové pixely jako originál, celé násobky by poměr stran zkreslily. CRT efekt
      také ne (vkusová věc, ne věrnost)

### Krok E: plynulost
- [x] Snímky v rytmu monitoru místo časovače po 14 ms
- [x] Pevný takt logiky 60,2 Hz, zobrazení s interpolací polohy scrollu
- [x] Snímek rovnou ve velikosti okna, plocha se nemění při každém snímku
- [x] Zamítnuto po měření: sazba stránek dopředu ve vlákně. Sazba trvá 1,6-2,4 ms, tedy zlomek
      snímku (16,7 ms), a přechod mezi stránkami stejně probíhá během stmívání

### Krok E2: hyperoptimalizace plynulosti
- [x] Měření časování snímků v aplikaci (`PARENISTE_FRAMESTATS=1`, `--bench-scroll N`)
- [x] GPU prezentace jako hlavní cesta, CPU jen záložní
- [x] Načasování: FIFO s nejvýš jedním snímkem ve frontě; změřeno 0 zpožděných snímků,
      p99 intervalu 17,1 ms při 60 Hz. `VK_KHR_present_wait` není potřeba (a `wgpu` ho nenabízí)
- [x] Zvuk současně s obrazem: pevný buffer 256 vzorků
- [x] Vstup z touchpadu se promítá do zobrazení hned, ne až v dalším kroku logiky
- [x] Ověřeno na 60 Hz notebooku (vyšší frekvence: viz `dalsi-etapy.md`)
