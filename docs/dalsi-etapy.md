# Další etapy

Architektura je hotová ([`architektura.md`](architektura.md)). Tady je obsah a nové platformy,
které na ní stavějí.

## Zpřehlednění kódu
Doporučené pořadí: 1 → 2 → 3 (připraví půdu pro číslo 5), body 4-7 průběžně. U každého kroku
musí zůstat beze změny otisky všech stránek a test shody GPU s CPU (`cargo test`).

1. **`Issue` dělá příliš mnoho (`par94.rs`).** Čte tabulku souborů z EXE, hledá konstanty v kódu
   přehrávače podle vzorů instrukcí, počítá palety a vydává obrázky i zvuky.
   - [ ] Rozdělit na kontejner souborů, rozbor kódu přehrávače, palety a zdroje (obrázky, zvuky)
   - [ ] Abstrakce "zdroj čísla": číslo z EXE (č. 1-4) nebo z DM archivu (č. 5+)
2. **`App` je jeden velký objekt (`app.rs`)** s více než dvaceti poli; platnost určují kombinace
   `Option` a samostatného příznaku obrazovky.
   - [ ] Stav nesoucí data: `Screen::Shell(…)` / `Screen::Issue(Viewer)` místo příznaku vedle `Option<Viewer>`
   - [ ] `Output::Gpu(Presenter)` / `Output::Cpu(Surface)` místo dvou `Option` vedle sebe
   - [ ] Zvuky a dialog jako samostatné části
3. **Zbývající `if version() …` mimo profil.**
   - [ ] Úvodní stránka, režim menu/řada a výchozí zaškrtávátka do profilu prohlížeče, ať jsou
         rozdíly čísel na jednom místě (sazba už je v `EngineProfile`)
4. **`par94tex.rs` míchá textury a scroll.**
   - [ ] Rozdělit na `textury` a `scroll` (originál, kolečko, touchpad, setrvačnost, náraz)
   - [ ] Nepoužívaný `scroll.rs` (scroll z CiA) jasně označit jako základ pro číslo 5 (Machina)
5. **Ladicí konstanty roztroušené po kódu.**
   - [ ] Krok kolečka 112, zrychlení touchpadu 3x, tření setrvačnosti, pružina odrazu, délka
         stmívání, náběh zón na jedno místo s komentářem, co dělají a proč mají danou hodnotu
6. **Přepínače příkazové řádky v `main.rs`.**
   - [ ] `--dump`, `--shell-ppm`, `--bench-scroll`, `--rada`/`--menu` do malého samostatného modulu
7. **Nástroje v `tools/`.**
   - [ ] Emulátor (jeden velký skript) a jednorázové skripty z `tools/re/` sjednotit do jednoho
         nástroje s podpříkazy (`regen`, `cmp`, `shift`, `gaps`…)

## Další optimalizace
Doporučené pořadí: 1 a 2 (jednoduché, měřitelné, hlavně na notebooku), pak 3; bod 4 jen s měřením
a s posouzením pocitu, protože sahá na pocit ze scrollu.

1. - [x] **Nekreslit, když se nic nehýbe** (hotovo 5. 12. 2026). Snímek si řekne každá událost (myš,
         klávesa, kolečko, okno); další snímky jen dokud se hýbe scroll nebo stmívání
         (`OldScroll::is_moving`, `Viewer::is_active`, `App::request_next_frame`). Zvukový výstup se
         po 2 s ticha a klidu uspí (`Audio::sleep_if_idle`) a probudí se při události nebo před zvukem;
         probuzení přidá 1,2 ms (test `probuzeni`). Změřeno `--bench-idle 10`: v klidu 590 snímků
         za 10 s → 2, procesor v klidu 2,4 % → 0 ms za 10 s (pod rozlišením měření).
2. - [x] **Shell a dialogy na GPU jen při změně** (hotovo 5. 12. 2026). Na GPU je navíc textura
         překryvu (shell, nebo MiniHelp s průhledným okolím) a kurzor libovolné velikosti; vše se
         nahrává jen při změně (`present::GpuState`: verze obrazovky shellu, otisk stavu dialogu,
         jedinečné číslo stránky). Stránka čísla zůstává na grafice i pod dialogem a během shellu.
         Změřeno na baterii, kurzor krouží (`--bench-shell 6`, `--bench-help 6`): práce CPU na snímek
         shell 1,41 → 0,70 ms, MiniHelp nad stránkou 1,66 → 0,64 ms; procesor 11 % → 6,2 %
         a 12,3 % → 6,7 %. Zbytek (asi 0,6 ms) je společná cena předání snímku, stejná jako při scrollu.
         Testy `gpu_shell` a `gpu_minihelp_nad_strankou`: GPU = CPU bit po bitu.
3. - [x] **Celá obrazovka a přímé zobrazení (direct scanout)** (hotovo 5. 12. 2026). Celou obrazovku
         zapíná zkratka Hyprlandu (např. Super+F), v aplikaci navíc F11 / Alt+Enter a `--fullscreen`.
         Aplikace posílá neprůhledné snímky (`CompositeAlphaMode::Opaque`, XRGB8888) a má třídu okna
         `pareniste` (spouštěč, pravidla oken). Hyprland pak (podle `hyprctl -j monitors`:
         `directScanoutTo`, `directScanoutBlockedBy`) posílá snímek rovnou na displej. Změřeno při
         scrollu přes celou obrazovku 1920x1200: procesor Hyprlandu 540-560 → 280-300 ms za 8 s,
         vytížení grafiky 7 → 4-5 %, aplikace 0 zpožděných snímků.
         Hyprland to má ve výchozím stavu vypnuté. Jen pro Pařeniště stačí v jeho konfiguraci:
         `hl.config({ render = { direct_scanout = 2 } })` a
         `hl.window_rule({ match = { class = "^pareniste$" }, content = "game" })`
         (ověřeno za běhu přes `hyprctl eval`).
4. - [ ] **Kratší zpoždění kolečka a šipek.** Interpolace drží obraz o jeden krok logiky (~16 ms) za
         vstupem (touchpad už ne). Zkusit extrapolaci místo interpolace; hlídat, aby se nezměnil
         pocit z originálního scrollu.
5. - [ ] **Zvukové vlákno bez zámku.** Mixer si každý blok zamyká seznam hrajících zvuků; když ho drží
         hlavní smyčka, může zvuk ojediněle lupnout. Fronta bez zámku (prevence, dnes neměřeno).
6. - [ ] **Rychlejší start.** Náhledy v shellu dnes vysází titulní stránky všech čísel při startu; s 19 čísly
         by to bylo znát. Sázet líně nebo ukládat do cache.
7. - [ ] **Drobnosti.** Prohlížeč si při otevření čísla dělá jeho kopii (pár MB), sdílet ji. Emulace
         originálu běží několik minut, víc ji paralelizovat (jen nástroje, ne aplikace).

## Ověření na rychlejším monitoru
- [ ] `--bench-scroll 20` na monitoru 120/144/240 Hz: 0 zpožděných snímků, interval odpovídá frekvenci

## Webová verze (WASM)
Jádro (`machina-core`) se pro `wasm32-unknown-unknown` překládá.
- [x] První verze `crates/deus-ex-machina-web` (5. 12. 2026): prohlížeč čísla 1-4 nad `machina-core`,
      snímek skládá CPU ve WASM do plátna (stránka přes celé okno, paralaxa, původní kurzor,
      stmívání, odkazy, pravé tlačítko zpět, kolečko, zóny, šipky). Kreslí se jen při pohybu.
      Sestavení a lokální server: `tools/web.sh` (http://127.0.0.1:8094/target/web/), data čísel
      z `CISLA_PARENISTE` přes server, do WASM se nevkládají. WASM 1,6 MB (z toho 1,5 MB písma
      Machiny z `data/dm.dm`). Ověřeno v Chrome.
- [x] Komponenta `<deus-ex-machina src="...">` pro snadné vložení do stránky
      ([`web-komponenta.md`](web-komponenta.md)), paralaxa a stránkové prolínání (výpočty
      sdílené s Linuxem v `machina_core::par94fx`)
- [ ] Zvuk, shell s výběrem čísel, MiniHelp a dotyk na webu
- [ ] `deus-ex-machina-web`: winit + WebGPU (`machina-present` s backendem `webgpu` místo Vulkanu)
- [ ] Načtení čísla od uživatele (přetažení nebo výběr souboru); data čísel se do aplikace nevkládají
- [ ] Zvuk přes Web Audio (`cpal`)

## Číslo 5 (první číslo pro Deus ex Machina)
Číslo 5 už nemá vlastní přehrávač, takže pravdou je engine Machiny. Ten se mezi rokem 1995
a verzí 3.52 (náš zdroják) vyvíjel, a proto je potřeba u každého rozdílu rozlišit, co platí
pro Machinu z doby čísla 5. Rozbor formátu je v `vyvoj-enginu.md`.
- [ ] Zdroj čísla jako abstrakce: číslo z EXE (č. 1-4) nebo z DM archivu (č. 5+), shell najde oboje
- [ ] Hlavička stránky podle `TransPageHeader`, řádky `klíč:hodnota`, paleta stránky z `pal:`
- [ ] Obrázky formátu X z archivu (hlavička a paleta v souboru), rozměr v odkazu `(640,400)`
- [ ] Tlačítka `a-Text` a jejich odkazy
- [ ] Fonty, barvy textu, styly nadpisů a kurzor z Machiny (dřív z kódu přehrávače)
- [ ] `EngineProfile` pro Machinu (porovnat s č. 3-4: šířky písma, okraj nadpisů, čtení obrázků)
- [ ] Měřítko pravdy: emulace `DM.EXE` (chráněný režim, DPMI, výrazně těžší než č. 1-4),
      nebo screenshoty originálu; rozhodnout

## Hudba
- [ ] Přehrávač S3M v `machina-core` (čistý výpočet vzorků), hlavička `mus:` u stránek

## Další čísla
- [ ] Čísla 6-19 (zipy v `CISLA_PARENISTE/`), každé zkontrolovat na změny enginu
