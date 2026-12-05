# Formáty dat a chování originálu

Technický popis zjištěný reverzní analýzou: kontejnery a stránky čísel, obrázky, palety, sazba,
scroll, kurzor, zvuky, shell Machiny. Adresy (`0x...`) jsou v kódu přehrávačů (stub EXE čísla)
nebo v datovém segmentu (`DS:`). Psáno bez diakritiky tam, kde jde o přepis poznámek ze zkoumání.

## Zdroje originalu

Klonuji se do `reference/` (je v `.gitignore`, do repa nepatri):

```bash
mkdir -p reference && cd reference
git clone https://github.com/StepanHrbek/Machina.git   # engine, 24k radek Pascalu (SRC/*.PAS)
git clone https://github.com/StepanHrbek/CiA.git       # knihovna: VGA, scrolling, fonty, loadery, mys...
git clone https://github.com/StepanHrbek/RAIN.git      # prehravani zvuku (Win/emulatory)
```

Overeno na commitech Machina `307c176`, CiA `d2057fb`, RAIN `e810c22`.
Zdrojaky jsou v Kamenickych/CP852, cist pres `iconv -f cp852 -t utf8 | tr -d '\r'`
(cestina v komentarich je stejne vetsinou bez diakritiky).

Nejdulezitejsi soubory:

| Co | Kde |
|---|---|
| Format DM archivu | `Machina/SRC/DMFILE.PAS` (`LoadDM`) + konstanty `DATA.INC` |
| Format stranek, formatovani textu | `DMTEXT.PAS`, `WRITER1.PAS`, `WRITER2.PAS`, `DMWRITER.PAS` |
| Hlavni smycka, navigace | `DM.PAS`, `SUPP.PAS` |
| Atomy (interaktivni prvky na strance) | `ATOMS.PAS`, `DMATOMS.PAS` |
| Skripty `.SCR` (jazyk Parlan) | `DMSCRIPT.PAS`, `Machina/SRC/PARLAN/` |
| Plynuly scrolling, VGA rezimy | `CiA/CIA/SCROL.PAS`, `VGA.PAS` |
| Bitmapove fonty `.FN` | `CiA/CIA/FONTY.PAS`, `FN.PAS` |
| Loadery obrazku (X, GIF, PCX, TGA, FLC...) | `CiA/CIA/LD*.PAS`, `FLC*.PAS` |
| Uzivatelska dokumentace (cesky) | stranky `!*.CZ` v `Machina/SRC/DM/` a v `data/dm.dm` |

## Co uz vime o datech

### DM archiv (hotovo, `machina-core/src/dm.rs`)
- Hlavicka `Dement's MagZine Format 352 \xFE Root "jmeno"\r\n\r\n\0`, addon ma `AddOn "x" for "y"`.
- Pak `u16 firstfileofs, u16 flags, u16 pocet`, Pascal string popisek, zamaskovany seznam souboru
  (`(b - 39) xor predchozi_bajt`), pak data souboru za sebou.
- **Delka souboru v seznamu je 3 bajty big-endian** - BP vyhodnotil soucet `getbyte` zprava doleva.
- Projekt = jeden root DM + volitelne addony (napr. Pareniste 23 = `par23a.dm` + `par23b.dm` + `par23c.dm`).
- Nezkompilovany projekt = slozka se souborem `TITLE` a volnymi soubory (vyvojovy rezim, budeme chtit taky).
- Verze: Machina 3.52 cte DM verze <= 359; `minVerze` urcuje dolni mez.
  **Starsi cisla Pareniste mohou mit starsi verzi formatu** - overit, az budou data.

### `data/dm.dm`
Systemovy DM z originalu (122 souboru, GPL): dokumentace, fonty `.FN`, kurzor `!MOUSE.X`,
zvuky (IFF 8SVX, WAV), hudba (XM, S3M), skripty `.SCR`, obrazky PNG/JPG/GIF, FLC, `.VEC`.
Slouzi jako testovaci data i jako runtime zaklad.

### Stranky (textove soubory, Kamenicky)
- Hlavicka radky `klic:hodnota`: `nfo`, `tem` (sablona), `fnt` (seznam fontu), `tex` (textura pozadi),
  `pal` (paleta), `siz` (sirka x vyska), `pos` (posledni pozice scrollu).
- Pak `\xDD^0,185,0,324\xDE` (okraje?) a text s ridicimi kody `\x11` + znak
  (`\x11c...\x11a` nadpis, `\x11e`, `\x11 1`/`0` prepinani fontu?). Rozlustit z `DMTEXT.PAS`.
- Kodovani **Kamenicky (KEYBCS2)**, `machina-core/src/kamenicky.rs`.

## Rane Pareniste 1994 (cisla 1-3, slozka `CISLA_PARENISTE/`)

**Kazde cislo meni nebo rozsiruje engine.** Co se mezi cisly zmenilo, se popisuje slovy
v [`docs/vyvoj-enginu.md`](docs/vyvoj-enginu.md) - pri kazdem novem zjisteni o cisle ho aktualizovat.
Nize jsou technicke podrobnosti (adresy jsou u c. 1, pokud neni receno jinak; c. 2 ma vse jinde,
emulator `tools/par94emu.py` je hleda podle vzoru v kodu, trida `Layout`).

Data cisel (zipy `Pareniste.01.zip` az `.03.zip` (zari-prosinec 1994). Slozka je v `.gitignore`,
je to komercni obsah, do repa nepatri. **Neni to jeste format DM** - je to predchudce Machiny
(Dement + Shark, mode X, 386 + EMS). Rozbalovat jen do scratchpadu.

### Kontejner (overeno na vsech 3 cislech)
- `PARENIxx.EXE` = MZ stub (prehravac) + prilepena data. Base dat = `delka_souboru - konec_posledniho_souboru`
  (c.1: 78912 = konec MZ obrazu, c.3: 108480 = taky, c.2: 89768, za stubem je jeste 2584 B neceho, overlay zacina `heh?`).
- Tabulka souboru je **ve stubu**, zaznamy po **29 bajtech**:
  `string[13]` jmeno (1 + 13 B, doplneno nulami), `u32 offset` (od base), `u32 delka`,
  `u16 sirka`, `u16 vyska`, `u8 pocet_barev`, `u16 offset_palety`.
- Za tabulkou je seznam jmen stranek (Pascal stringy, asi poradi/menu).
- c.1: 57 souboru (`ed19.exe` = vnoreny editor "verze 1.9", 36 stranek, 20 obrazku),
  c.2: 82 (navic zvuky `*.s`, napr. `goback2.s`), c.3: 87 (zvuky `*.raw` vcetne `goback.raw`,
  `kit.arj`, `dark.sid`). `PARENI03.DAT` (1 MB) v tabulce neni, zatim nevime co to je.
- Hudba: volne `*.S3M` vedle EXE.

### Obrazky `.x` (v teto rane verzi)
- **Nekomprimovane**, presne `sirka*vyska` bajtu (320x200, titulka 640x260, logo 300x85).
- Pouzivaji horni cast palety: indexy `256 - pocet_barev .. 255` (jako pozdejsi CiA format X).
- Zasobnik palet je ve stubu na zacatku kodu (c. 1: `0x8C0` = velikost MZ hlavicky):
  `pocet_barev*3` 6bit RGB a za tim oddelovac `0xC3`; `offset_palety` je offset do zasobniku.
  Hleda se automaticky (`par94::Issue::find_palette_store`).

### Zakladni paleta prehravace (overeno disasemblaci stubu c. 1)
- Data segment BP programu: `DS = 0x1082` -> v souboru `0x110E0`. Paleta v pameti `DS:0x920C`,
  na DAC jde s jasem (`out = val*jas >> 8`, nad 63 -> 63), tim se dela ztmaveni pri prechodu.
- Indexy 1-24 (init na `0x4E9C`): 6 zakladnich barev `(30,30,63) (30,63,30) (63,30,30) (63,63,0)
  (63,63,63) (0,63,63)`, kazda ve 4 jasech `v*k/4`, k = 1..4.
- Indexy 25-40 (fce `0x1FE7`): 16barevny prechod, typ 0-3 ze 4. znaku hlavicky stranky
  (0 seda, 1 do cervena, 2 do zelena, 3 do modra). Prepsano v `par94::Issue::base_palette`.
- **Rezim: mode X 360x464** (CRTC tabulka ve stubu na `0x1F75`: hde 90 znaku, vertical display end 463,
  bez zdvojeni radku). Presne to `res:360x464`, ktere Machina dava prevedenym strankam.
  Na monitoru 4:3 jsou pixely siroke; proto se obrazky 320x200 svisle zdvojuji.
- Screenshoty z oldgames.sk (cele stranky) jsou svisle zmensene na spravny pomer, nemerit z nich v pixelech 1:1.

### Stranky - jak se definuji pozice a zarovnani (z kodu, ne odhad)
Prevod: `DMTEXT.PAS` (`TransNewslpHeaders`, `TransOthers`, `TransChgfnts`). Kresleni: `DMWRITER.PAS`.
- Hlavicka `RRRG`: R = pocet radku po 16 px, G = typ prechodu pozadi 0-3. Stub cte G na `0x381E`.
  **Paleta pozadi je tedy definovana per stranka**, nezavisi na obrazcich (Al-Qadim `1763` modra, Reunion `2291` cervena).
- `^SXXXYYYZZZ` novy sloupec. Cisla jsou trojmistna **se znamenkem modulo 1000** (`977` = -23).
  - Kazdy sloupec k si zapise dve "pulky": `2k-1` = (stred, vrsek) a `2k` = (stred, konec po vysazeni).
    Pulka 0 = (0, 0). `S` je index pulky, ke ktere se novy sloupec vaze (rodic).
  - Stred = stred rodice + `X + (Z - sirka_rodice) div 2` (u rodice 0 navic `X - 76`), tzn. X je
    levy okraj vuci levemu okraji rodice. Vrsek = Y rodice + `Y*16`. Z = sirka.
  - Priklad titulka c. 1: `^2977969184` = navazat na konec sloupce 1 a o 31 radku nahoru -> "1. cislo" pres monitor.
- Zarovnani (`WRITER2.PAS`, uvod; vychozi format starych stranek = 1 do bloku):
  kratky radek se centruje, dlouhy se lame do bloku s prvnim radkem odsazenym o 24 px (`slpOdsazX`),
  posledni radek doleva; radek zacinajici tabulatorem (`@`) od kraje.
- `|X` velky nadpis: velke pismeno font `big_0.fn`, male `bigpul_0.fn`, `|X-` `bard_0.fn`.
  Barva podle pismene = tabulka stinovani z dat prehravace (viz nize), vzdalenost od okraje jako
  CiA "blob" (`FONTY.PAS`: obrys 1, obtahy 2..7, zbytek 8).
- `\x7F` + X + text = tlacitko, na dalsim radku jmeno cilove stranky.
- `~jmeno.x` obrazek: vystredeny na stred sloupce, sirka 1:1 (muze pretekat obrazovku), vyska zdvojena;
  `~.` polovicni sirka, `~-` bez zdvojeni. Y sloupce se posune o vysku obrazku.
- `` `a ``-`` `d `` barvy textu z dat prehravace (viz nize).
  Neznamo: proc je `` `b`a `` na kratkem radku oranzove (Reunion "V RUBRICE"); zatim kreslime zelene.
- `` `e `` / `` `f `` font `tenkejh.fn` / `tenkejhb.fn`, normalni `tenkej.fn` (vse v `data/dm.dm`).
- `\xA7` + text = azurovy "mramorovy" pruh s cervenym textem. `\x93` = zacatek tabulky
  "popisek: hodnota" (popisky azurove zarovnane doprava ke stredu, hodnoty zlute).
- `\xC4` vodorovna cara, `\xB3` svisla.

### Data za tabulkou souboru (stub c. 1, DS `0x1A30`..)
- 3 nulove bajty, pak **seznam 29 stranek** (string[8], 9 B): `mainpage, uvodnik, cm, sango, ... anketa`.
- Par bajtu neznameho vyznamu, pak zakladni barvy (6x RGB), pak **10 tabulek stinovani nadpisu**
  po 8 B (pismeno A.. = tabulka 0..; vzdalenost od okraje 1..8 -> index palety). Napr. C = `01 02 03 04 04..`
  (modra), F = `0d 0e 0f 10 10..` (zluta), B = `0e 0f 0b 0c 0c..` (zluty okraj, cervene nitro = "oranzova").
- Za nimi 4 dvojice barev textu `` `a ``-`` `d ``: `08 07`, `0c 10`, `10 0f`, `14 13`
  (zelena, cervena/zluta, zluta, bila). Kreslime prechod druha (nahore) -> prvni (dole).
- Nacita `par94::Issue::parse` (`page_order`, `heading_tables`, `text_colors`).

### Nastaveni prehravace = hlavicka vlastniho EXE
- `[0x4B52]` se pri startu cte z hlavicky MZ, pole e_ovno (offset `0x1A`); stranka `setup` ho
  zapisuje zpet do souboru (`0x21CD`). Jedna z kopii c. 1 ma 3.
- Bit 0 = "system prohlizeni": 0 = **rada stranek** (start `mainpage`, leve = dalsi ze seznamu,
  prave = predchozi), 1 = **menu** (start `mainmenu`, leve jen odkazy, prave = zpet v historii).
  Bit 1 = priste se neptat. Start: vzdy nejdriv `presents`, pak `mainmenu` / `mainpage` (`0x435D`).
- Prohlizec: vychozi podle EXE, prepinace `--rada` / `--menu`.

### Mys (stub c. 1, rutina `0x48EE`, kod udalosti `[0x4B0C]`: 2 = leve, 8 = prave)
- Mys jde pres `int 33h/0Ch` obsluhu `CS:0x2C83` (maska `AX & 0x2A`, X je zdvojene).
- Klik v pruhu stranky x 169..359 (`0x4AD8`) jde nejdriv na otazky ankety (radky s `:`).
- Leve: nejdriv zaskrtavatka na radku pod kurzorem (tabulka `0x95A9`, jen stranka `setup`), pak odkazy;
  jinak (krome stranek `setup` a `anketa`) `[0x1B3A]++` = **dalsi stranka ze seznamu**; za 29. konec programu.
- Prave: kdyz je historie (`[0x1B39]` hloubka, zaznamy 0x209 B od `0x9923`), zpet v historii;
  jinak `[0x1B3A]--` = predchozi stranka ze seznamu; na prvni konec programu.

### Textura pozadi (stub c. 1, `machina-core/src/par94tex.rs`)
- Generator `0x306A` (jednou pri startu, po `Randomize` = podle casu, tedy pokazde jina):
  64 KB buffer = 256x256 hodnot 34; 800x nahodne "zesvetli" (`0x3011`: <40 -> +1) zkoseny ctverec 15x15
  (radek o 258 B dal); pak 59 kol x 10 dvojic "chodcu" (krok 0-20 vpravo a 0-20 dolu, `Random(21)`),
  sudy zesvetluje, lichy ztmavuje (`0x303C`: 26..40 -> -1, radek o 260 B dal).
  Vychozi pozice chodcu = neinicializovany zasobnik (my nahodne). `Random` = BP7 LCG `*0x08088405+1`.
- Stranka bere pozadi radkem: radek L (512 px) = 512 bajtu od `L*256` (`0x2D2D`) -> prava pulka je
  o radek posunuta. To je ta "podivna deformace". Barvy = paleta 25-40 podle typu prechodu stranky.
- Mramor `0xA7` (`0x3920`): bit 1 pixelu pozadi -> barva 0x18 / 0x17, text barvou 9.

### Textura a paleta pozadi c. 3 (`par94tex::Textures`, `Issue::page_palette`)
- `0x6B74(pismeno - 'a')`: textura se generuje jednou (bit v `[0x394C]`) do EMS stranek `4n..4n+3`
  (handle `[0x3948]`, mapuje `0x65F0`), segment `[0x394E]`. Stranky c. 3 pouzivaji jen `a`, `b`, `z`.
  - `a`: vypln 0x22, 800x `0x6B1B` (= brighten z c. 1), 60 kol x 10 dvojic: sudy chodec
    `uhel += 0.2` (Real48, pocatek neinicializovany), krok `Round(cos*40 + Random(2)) + 256*Round(sin*30 + Random(2))`
    (RTL `1449:10BD` = Cos, `10D0` = Sin, `0FB7` = Round, overeno spustenim v Unicornu), lichy jako c. 1.
  - `b` (`0x6D00`): vypln 0x1E; 4x65536: `al = tex[si]; si += 2; di += 0x100 + (al&1 ? 0 : 3); tex[di]++`;
    pak 4x pres celych 64 KB `tex[i] = (tex[i] + puvodni tex[i-1] + 1) >> 1` (8bit). Deterministicka,
    test `vlnky_jako_original`.
  - `z` (`0x668C`): stranka cela barvou 0x1A.
- Mapovani na stranku (`0x662A`): radek L = 512 B od `L*256`, ale stranka zacina 16 radku textury dal
  (overeno na `b`: 100 % mimo obsah). V Rustu je textura c. 3 pootocena o 16*256.
- Prechody (`0x5394`) maji stejne vzorce jako c. 2, nove je zesvetleni `0x5704`:
  `v = min(63, v * ([0x8D44] + 7) / 7)` pro 48 bajtu od `[0x3954]*3`; `[0x8D44]` = 12. znak hlavicky.
- Vyska stranky c. 3 = (radky z hlavicky - 2) * 16 (emulace vsech stranek krome rozsypane `tanda`).
- `~.jmeno` = polovicni meritko (sirka /2, bez svisleho zdvojeni).
- Nadpis Bard: maska musi mit dole rezervu (velka pismena maji kudrlinky pod uctiari); pred kreslenim
  se obdelnik `x0-2 .. x0+tw+2`, `y-16 .. y+h` vrati na pozadi (urizne ocasky nadpisu nad nim).
- Cara `─` v c. 3 silna 2 px.

### Pareniste 4 (`CISLA_PARENISTE/rozbalene/PAR04`, rozbaleno ze zipu)
- Base dat = konec obrazu MZ (111536), tabulka jako c. 3, soubor 1 = `PARENI04.DAT`.
- Obrazky `*.x` = RLE bez hlavicky (`ximg::decode_rle_p4`): `1 n b` = (n-1)x b, `2 n b` = (n+255)x b,
  jinak pixel. Overeno na `landing.x` (emulace titulky, radek obrazku = 640 px) a na delce u 40 ze 45
  obrazku; 5 obrazku (s_cc014, cyber007, dweb2, wacky1, cyber016) skonci driv, zbytek pruhledny.
  `Issue::image`: kdyz je soubor kratsi nez w*h, je komprimovany.
- Tabulky barev za `TABLE_A` nemaji ukoncovaci skupinu s nulou: konec i podle hodnot (>40 a ne FB-FF).
- `version()` vraci 3 (22 tabulek nadpisu), chovani jako c. 3 (radky - 2, zesvetleni).
- Emulator funguje bez uprav (`--mode menu`, `--links`/`--visit`). Stranky s fotkou na pozadi
  porovnavat po barvach: `scratchpad/re3/rgbcmp.py` (maska by fotku brala jako popredi).
- Zesvetleni prechodu `(k + 5) / 7` (c. 3: `+ 7`), `Issue::bright_base` se cte z kodu (`0x5936`).
- Bard (c. 3 i 4): barva = index pismene + 1, odlesk + 2; tabulky stylu nepouziva (`0x81E1` -> `0x6F73`).
- POZOR: "cisteni pozadi pod nadpisy" (pulky nadpisu v obsahu c. 4, ocasky `Dopisy` c. 3) byla chyba
  emulatoru, ne originalu. Program mapuje stejnou EMS stranku do dvou oken naraz a emulator okna
  kopiroval; ted je sdili (`mem_map_ptr`) a original kresli nadpisy cele. Z Rustu odstraneno.
- Cary `\xC4` a ramecek `\xB3`: barva `[0x3CC1]`, na zacatku stranky 0x18, `\xB3` ji nastavi na
  aktualni barvu textu `[0x8288]` (pri bitu `[0x47A6]&1`, bereme jako zapnuty). C. 3 stejne (`[0x395F]`).
- `version()` = 4 podle `bright_base == 5` (jinak tabulky jako c. 3). Kurzor v EXE po 2 bajtech na pixel (barva, 1).
- Otevrene: sazba, hudba S3M,
  setup prostrednim tlacitkem.

### Sazba podle prehravace (overeno pixelovym porovnanim, `tools/par94cmp2.py`)
- Sirky znaku z pisma 8x16 v programu (`Issue::text_widths`): adresa pisma a konstanty se ctou z kodu
  (c. 1 `0x4F1D`: jedno pismo, mezera 6; c. 2-4 `0xA13F`: text = `DS:0x30`, velke nadpisy = `DS:0x8D0`,
  mezera 5). Sirka = posledni sloupec + 2 (po prepoctu posunu). FN fonty Machiny maji jine sirky.
- Lamani: slovo se vejde, jen kdyz konci ostre pred okrajem (`jb`). Zarovnani do bloku: kazda mezera
  `extra/gaps`, zbytek po bodu poslednim mezeram (`0x71B5`). C. 1 ma text o bod vpravo.
- Velke nadpisy: znaky po `k*(w-1)+1` (w ze sirek nadpisoveho pisma, k = 8/4); levy okraj c. 1
  `stred - (tw-k+1)/2 + k/2 - 1`, c. 2-4 `stred - tw/2 - 1`; rezimy FC-FF (vyrazene) o dalsi bod vlevo
  a se sirkami z FN (jina rutina `0x6940`). Bard `stred - tw/2`.
- Obrazek posune text jen o cele radky (`dh / 16 * 16`).
- Spolecna paleta obrazku stranky, prvni obrazek vyhrava (dalsi jsou v originale barevne rozbite).
- Obrazky (c. 1-3, `0x3B3B`/`0x45AF`/`0x7A5C`) se ctou po kusech `(65535 / sirka) & !7` radku; po
  kusu se vyska posune jen o cele bloky 16 radku (`(radky*k) >> 4`), dalsi kus prepise konec
  predchoziho. U polovicniho meritka chybi radky (`ukm04` 427 px: kusy 152, videt 144), u zdvojenych
  vychazi posun "jen po celych radcich" (`pareni.x` 520 -> 512). C. 4 (RLE) bez kusu.
- Emulator: po `PAR94_PAL_WAIT` dilcich (vychozi 25) vypise stranku znovu cele i s paletou a na dalsi
  stranku klika az potom. C. 3 a 4 potrebuji 150 (jinak paleta predchozi stranky nebo nedokreslena
  stranka), c. 1 naopak 25 (po 150 uz ma titulka jinou paletu). Vse dela `tools/re/regen.sh`,
  porovnani `tools/re/all.sh` (vypisy v scratchpadu `n1`, `n1m`, `n2`, `n2m`, `n3_*`, `n4_*`).

### Stranka 512 px, obrazovka 360 (stub c. 1)
- Videopamet ma radek 128 B = 512 px, hardwarovy scroll nastavuje start address (`0x2946`).
- Stranka je 512 siroka, obrazovka ukazuje 360, zacina se na x = 76 (proto `X - 76` u sloupcu).
  Overeno: stav stranky (0x209 B od `0x9728`: radky, kurzor, scroll x/y...) se pri otevreni kopiruje
  ze sablony `DS:0x1BAA` = radky 0, kurzor (256, 220), **scroll x 76**, y 0. `0x2946` nastavuje
  start address `y*128 + x/4` a pixel panning `x%4`; klik pocita `kurzor_x + scroll_x` (`0x2B65`).
- Historie (`0x9923`, po 0x209 B) uklada cely tento stav, tedy i pozici scrollu; zpet ji obnovi.

### Scroll starych cisel (stub c. 1, `0x3FE7`..`0x4239`, `par94tex::OldScroll`)
- Kurzor u kraje: nahore < 80, dole > 384, vlevo < 40, vpravo > 320 (obrazovka 360x464).
  Sila = vzdalenost / 7, max 8. Do 20prvkoveho kruhoveho bufferu rychlosti se prida trojuhelnik
  (svisle `2*(n+1-i) div (n+1)`, vodorovne `3*(n+1-i) div (2n+2)`), kazdy snimek se posune o aktualni
  slot a ten se vynuluje. Vodorovne 0..151, svisle 0..`rows*16 - 464 - 1`. Na kraji jen stop, **bez odrazu**.
- Odraz se zvukem nam ze stubu c. 1 nevychazi; je v CiA (Machina), `machina-core/src/scroll.rs`
  (`Smoothin`, `!naraz.iff`). Mozna ho mela az pozdejsi cisla, overit na c. 2 a 3.

### Kurzor a dekorace
- Kurzor mysi 8x16 ve stubu (i v `ed19.exe`), barvy 13-16 = zluta ve 4 jasech (pruhovana sipka).
- Hned za nim dlazdice 8 px siroka (barvy 1, 11, 12, 24), asi okraj / dekorace, zatim nepouzito.

### Prohlizec `crates/pareniste`
`cargo run --release -p pareniste [-- cesta/PARENIxx.EXE [stranka]]`, vychozi je c. 1.
`--dump EXE stranka out.ppm` vysazi celou stranku (512 siroka) do souboru, kontrola bez okna.
Scroll a mys jako stub c. 1 (viz vyse), navic sipky nahoru/dolu, Backspace = zpet, Esc konec.
Prechod stranek ztmavenim (delka 180 ms odhad). Hudba S3M a zvuky cisel 2-3 zatim ne.

### Stranka setup a zaskrtavatka
- `\xFE` + text = zaskrtavatko. Sprity 12x16 jsou ve stubu hned za kurzorem: zaskrtnute (fajfka
  barvy 11/12), pak prazdne (ramecek 24, vypln 1). Ctverecek 88 px vlevo od stredu sloupce,
  popis 30 px za nim doleva/do bloku k pravemu okraji sloupce (zmereno v emulaci c. 1 i 2).
- `\xB3` = zacatek/konec svislych car po krajich sloupce, `\xC4` = vodorovna cara na horni hrane
  radku; barva 24 (Machina `ramecekColor` = 0,215,215). Pouziva se na ramecek nadpisu setupu.
- C. 1: na zacatku vse prazdne; posledni = OK, plati jen kdyz (1. xor 2.) a (3. xor 4.),
  nastaveni = 2. + 2*4. C. 2: 1.-3. prepinaji bity 2, 0, 1 (`0x5940`), 4. = OK + "samozrejme".
  Bit 0 v c. 2 = rada stranek (opacne nez c. 1). Bit 1 = setup priste vynechat (jinak start na `setup`).
- Rust: `Issue::version()`, `menu_mode()`, `ask_setup()`, `set_settings()` (jen v pameti, EXE se nemeni);
  tlacitko Setup v shellu otevre `setup` aktualniho (nebo prvniho) cisla.

### Zvuky cisla 2 (stub c. 2)
- Nahrani `0x2B39(n)` = zaznam `n+1` tabulky (indexy od 1: 1 dummy, 2 ok.s, 3 blbce2.s, 4 samozre2.s,
  5 tojecel2.s, 6 goback2.s) do karty; prehrani `0x2BAB(n)` na 8000 Hz (`push 0x1F40`), 8 bit bez znamenka.
- Volani: `0x57A9` prave tlacitko -> 5 goback2; `0x58D6`/`0x58DD` zaskrtavatka setup -> 2 blbce2 / 1 ok;
  `0x5977` setup OK -> 3 samozre2; `0x5B78` odkaz -> 1 ok; `0x5C94` dalsi stranka v rade -> 1 ok;
  `0x5D05` konec programu -> 4 tojecel2. Scroll zvuk nema.
- Rust: `Issue::sample(prefix)`, prohlizec je prehrava podle jmen (`ok`, `goback`, `tojecel`).

### Shell Machiny s tlacitky projektu (`crates/pareniste/src/shell.rs`)
Prepsano z `SRC/SUPP.PAS` (`ShowButts`, `MakeButt`, `Frame`, `InitMakeButt`, obsluha udalosti) a
`WRITER1.PAS` (`Str2BoxW`):
- Obrazovka 640x480, pozadi `!TITLE.JPG`. Horni lista 5 tlacitek (sirka `(Xres-x) div zbyva`,
  mezera `Xres div 40` za druhym): systemovy projekt (`doc` / "DM 3.52"), `set`/Setup,
  `help`/MiniHelp, `shell`/DOS shell, `bye`/Konec (texty z `LANG-MACH/LANG1.INC`, index +1).
  Nahledy hornich tlacitek jsou v dm.dm podle napisu: `!DOC.JPG`, `!SET.JPG`, `!HELP.PNG`, `!SHELL.PNG`, `!BYE.PNG`.
- Projekty: tlacitka `Xres/6 x Yres/6`, mezery `Xres/36`, `Yres/36`, ridke rozlozeni vystredene.
  V okenku nahled `thumbs\popisek` (133x100, ukladal se pri prvnim zobrazeni titulni stranky),
  jinak `popisek` fontem `bard.fn` zlute (200,200,0); dole nazev projektu `modern.fn`,
  aktualni projekt svetle (0,212,212), ostatni tmave (0,104,104). Ramecek `round((sir/Xres+vys/Yres)*Xres/220+1)`.
- Menu se otevira po startu, Esc, prostrednim tlacitkem, pravym na nejvyssi urovni; zvuk `!ting.iff`.
  Volba projektu `!dvere.iff` -> titulni stranka; Konec `!goodbye.wav`; nedostupne veci `!incorre.wav`.
- Kurzor Machiny `!MOUSE.X` (50x70, pro virtualni 1920x1440 -> na 640x480 tretinovy).
- Rana cisla nemaji hlavicku DM: popisek `P<cislo>`, nazev "Pareniste <cislo>".
- Cisla se hledaji v `CISLA_PARENISTE/rozbalene` (PARENIxx.EXE), base dat = konec obrazu MZ.

### Kolecko + original scroll dohromady (`OldScroll::step`, `OldScroll::wheel`)
- Neni v originale, rozsireni Rust verze.
- Kolecko: zub = 112 bodu (7 radku), touchpad 3x body okna prepoctene na stranku; dojizdi 1/2 zbytku
  za snimek, na kraji stranky se zbytek zahodi.
- Pri kolecku okrajove zony autoscrollu okamzite zmizi a rozjety autoscroll se zastavi. Po 400 ms
  klidu zony behem 1 s prijedou zpet z mista za okrajem obrazovky (gradient se posouva:
  vzdalenost v zone se zmensi o `(1 - zones) * sirka zony`), takze se autoscroll rozjizdi pozvolna.
  Bez kolecka presne original. Testy `kolecko_dojede`, `zony_po_kolecku`.
- Touchpad (`PixelDelta`), jen svisle (vodorovny pohyb prstu se ignoruje): stranka jde primo za prsty (bez vyhlazovani), po zvednuti prstu (Wayland
  axis stop -> `TouchPhase::Ended`) dojizdi prumernou rychlosti poslednich 5 snimku a brzdi
  `0.967` za snimek (iOS 0,998/ms). Prst v klidu pred zvednutim = zadny dojezd. Kolecko dojezd
  nema (u mysi by pusobil neprirozene). Test `touchpad_dojizdi`.
- Mekky nabeh svislych zon (neni v originale, ten zacina na 2 bodech za snimek): prvnich 16 bodu
  zony (1 radek) desetinna rychlost 0,3 -> 3 bodu za snimek, hloubeji originalni impulzy. Test
  `mekky_nabeh_zony`.
- Bocni zony (original ve vsech 4 cislech: x < 40 a x > 320) zamerne vypnute (rozsireni Rust verze);
  do stran sipkami doleva/doprava (`OldScroll::key_x`, impulz sily 8). Okno zacina uprostred (x 76).
- Naraz na kraj stranky (rozsireni Rust verze, v prehravacich c. 1-4 NENI, je z Machiny):
  `OldScroll::impact` pri prijezdu na horni/dolni kraj (ne kdyz uz tam stoji) pricte silu = rychlost
  a odrazi stranku polovicni rychlosti (pruzina `BOUNCE_*`, od 4 bodu), `display()` = poloha + odraz.
  Aplikace hraje `!NARAZ.IFF` z `dm.dm` s hlasitosti `sila / 10` (Machina `myUserSync`, `SUPP.PAS`).
- Zvuk: pevny buffer `cpal` 256 vzorku (`audio.rs`, `BUFFER_FRAMES`). Vychozi buffer pres ALSA/PipeWire
  byl 4410 vzorku (92 ms a vic), naraz pak znel zjevne po obrazu. Mereni velikosti bufferu:
  `PARENISTE_AUDIO_DEBUG=1 cargo test --release -p pareniste latence -- --ignored --nocapture`
  (`PARENISTE_AUDIO_DEFAULT=1` = pro srovnani vychozi buffer). Casova razitka ALSA backend nedava.
- Plynulost: snimky v rytmu monitoru (`pre_present_notify` + `request_redraw`), poloha se mezi kroky
  logiky 60,2 Hz interpoluje (`Viewer::smooth_scroll`), snimek se sklada primo ve velikosti okna
  (`Viewer::draw_scaled`, 2,4 ms pri 1920x1200).
- Tlacitko Setup a F2 otevrou primo stranku `setup` cisla.

### MiniHelp (`crates/pareniste/src/dialog.rs`)
Tlacitko MiniHelp a klavesa F1 (`kF1` -> `Menu_Help` v `SUPP.PAS`) otevrou textovy dialog CiA
(`dlgMenuKod` -> `dlgMenu` v `DIALOGY.PAS`, kresleni `TDialog` v `DIALOG.PAS`):
- titulek "Deus ex Machina <verze>", pod nim cara `─`, polozky `LeftRight(text, '(Fx)', 36)`:
  Toto menu (F1), Setup (F2), Stranky podle autoru (F3), Volba projektu (F4), Volba rozliseni (F5),
  Volba jazyka (F6), Export stranky (F7), [Hudba (F8) jen s RAIN], Nahla smrt (F12), Hlavni menu (Esc),
  [Editor palety (mezernik) jen nad neobrazkovou strankou - vynechano].
- Font `!14.FN` (`my_dlgPreInit` pro 401-480 radku), bunka = prumerna sirka A-Z x vyska fontu,
  dialog vystredeny. Barvy textmodu (`attrCol` ve `VGA.PAS`): `textlo` $38 = seda na tyrkysove,
  vybrana polozka `textbut` $1F = bila na modre. Ramecek `Frame` = 10 vnorenych sedych obdelniku.
- Otevreni zvukem `!ting.iff` (`my_dlgPostInit`). Sipky/Home/End/PgUp/PgDn, Enter, najeti mysi vybere,
  klik na vybranou potvrdi, F-klavesy primo, Esc a prave tlacitko zavrou (prave tlacitko je rozsireni Rust verze). Pamatuje si posledni volbu (`dlgHelpPresel`).
- F2 setup, F4 a Esc shell, F12 okamzity konec; F3/F5/F6/F7 v prohlizeci nemaji co delat -> `!incorre.wav`.
  F-klavesy funguji i bez dialogu (v shellu i v cisle).

### Porovnani s originalem v emulaci (tools/)
Original se spousti v emulaci procesoru (Unicorn, **ne DOSBox**), DOS/EMS/mys/porty/casovac jsou
nasimulovane v `tools/par94emu.py`. Stranka se vytahne z EMS (bloky 16 radku po 8 KB, 4 roviny
v poradi 3..0 po 2 KB, radek 128 B) hned po vypoctu palety (navraty z `0x1FE7`: `0x43CE`, `0x44D7`).

```bash
python3 -m venv tools/.venv && tools/.venv/bin/pip install unicorn   # jednou
tools/.venv/bin/python tools/par94emu.py CISLA_PARENISTE/rozbalene/PAR01/PARENI01.EXE /tmp/emu \
    --pages 5 --goto alqadim reunion sango          # --mode rada|menu
./target/release/pareniste --dump CISLA_PARENISTE/rozbalene/PAR01/PARENI01.EXE alqadim /tmp/emu/alqadim_rust.ppm
python3 tools/par94cmp.py /tmp/emu/alqadim.idx /tmp/emu/alqadim_rust.ppm.mask /tmp/emu/diff.ppm
```
`par94cmp.py` porovnava popredi (original: index mimo 25-40, Rust: maska), vypise skore a rozdily po pasech.

Zjisteno emulaci:
- Normalni text = **font 8x16 ve stubu** (c. 1 na `0x10F10`, glyf posunuty o 1 px, uctari radek 11),
  `TLUSTEJ.FN` je jeho prevod (shoda na pixel). Mezera v originale o 1 px sirsi.
- Velke nadpisy maji 8x / 4x rozmery maleho fontu; `BIG_0` / `BIGPUL_0` se tvarem shoduji,
  ale stred nadpisu sirsiho nez sloupec je posunuty (titulka +6 px). Cislice "1" se lisi.
- Obrazek: levy okraj `max(0, stred - sirka/2)` v souradnicich stranky (jako `PrintPic`).
- Stav (seed 1, c. 1): mainpage 91,5 %, mainmenu 73 %, sango 67 %, reunion 58 %, alqadim 50 %.
  Hlavni zbyvajici rozdil: rozdelovani mezer pri zarovnani do bloku a sirka mezery.


### Ostatni formaty k doreseni
`.FN` (fonty), `.X` (Dee obrazkovy format), `.VEC` (vektory), `.FLC`, `.SCR` (Parlan),
IFF 8SVX, moduly MOD/S3M/XM/IT (potreba cista Rust knihovna kvuli WASM).
