# Vývoj enginu Pařeniště číslo po čísle

Každé číslo Pařeniště vyšlo s vlastním přehrávačem (`PARENIxx.EXE`) a každý přehrávač je jiné
sestavení: něco přidává, něco mění, adresy v kódu se posouvají. Tady je slovy popsané, co se
mezi čísly změnilo, aby Rust verze uměla každé číslo zobrazit tak, jak vypadalo tehdy.

Technické podrobnosti (adresy, formáty bajt po bajtu) jsou v [`formaty.md`](formaty.md).
Všechno níže je ověřené přímo v kódu přehrávače nebo jeho spuštěním v emulaci procesoru
(`tools/par94emu.py`), pokud není výslovně napsáno "odhad".

## Společné pro čísla 1 a 2

- Přehrávač a data jsou v jednom `.EXE`: nejdřív program, hned za ním všechny soubory čísla.
  Tabulka souborů je uvnitř programu (záznamy po 29 bajtech: jméno, poloha, délka, rozměry
  obrázku a odkaz na jeho paletu).
- Obrazovka 360x464 v režimu "mode X", stránka je ale široká 512 bodů a dá se posouvat i do stran.
  Řádek stránky je vysoký 16 bodů.
- Obrázky nejsou komprimované, každý má vlastní kus palety v horní části (barvy 256 minus počet barev až 255).
- Spodní část palety si přehrávač počítá sám: 6 základních barev ve 4 jasech a 16barevný
  přechod pro pozadí. Typ přechodu má každá stránka ve čtvrtém znaku hlavičky.
- Pozadí je náhodná textura 256x256, kterou program vygeneruje při startu. Na stránku se lepí
  tak, že pravá půlka každého řádku je o řádek posunutá; odtud ty "zdeformované" šikmé pruhy.
- Za tabulkou souborů je pevné pořadí stránek ("řada stránek"), tabulky barev nadpisů a textů
  a šablona stavu stránky (kurzor 256,220, posun 76).
- Systém prohlížení se volí na stránce `setup` a ukládá se přímo do hlavičky `.EXE`:
  "řada stránek" (levé tlačítko další stránka, jako časopis) nebo "menu" (jen odkazy, jako diskmag).
- Scroll řídí kurzor u kraje obrazovky, plynule se rozjíždí a brzdí, na konci stránky se zastaví
  (odraz se zvukem je až z pozdější Machiny).

## Číslo 1 (září 1994)

- Běžný text má **tučný font** (v Machině ho najdeme jako `TLUSTEJ.FN`). Font je uložený v programu
  jako buňky 8x16 a písmena jsou v buňce posunutá o bod doprava.
- Barvy textu jsou jen 4 (`` `a `` až `` `d ``): zelená, žlutočervená, žlutá, bílá.
- Velké nadpisy mají 10 barevných stylů (písmena A až J za znakem `|`).
- Pozadí zná 4 typy přechodu: šedý, do červena, do zelena, do modra.

## Číslo 2 (říjen 1994) - co přibylo a co se změnilo

- **Tenčí písmo.** Běžný text je teď tenkým fontem (`TENKEJ.FN`), buňky 8x16 bez posunu.
- **Dvakrát víc barev textu:** 8 místo 4 (`` `a `` až `` `h ``), přibyla mimo jiné azurová.
  Značky `` `e `` a `` `f ``, které Machina později chápe jako přepnutí fontu, jsou tady barvy.
- **Víc stylů nadpisů:** 14 místo 10 (A až N). Nové jsou třeba azurovo-bílý (K, nadpis "číslo 2"),
  zelený s bílým obrysem (L), světle červený (M) a žlutý s oranžovým okrajem (N).
- **Nová pozadí:** k původním 4 typům přechodu přibyly 4 další (typy 4 až 7), barevně kombinované,
  např. zelenočervený na úvodní stránce `presents`. Vzorce jsou ze stejné rodiny jako u čísla 1
  a jsou ověřené na bajt proti původní funkci.
- **Tlačítka v menu** mohou být velkým fontem (velké písmeno za znakem tlačítka), stejně jako nadpisy;
  v čísle 1 se to v menu nepoužívalo.
- **Mluvené zvuky.** Číslo 1 žádné zvuky nemá. Číslo 2 má pět krátkých nahrávek uložených
  mezi soubory čísla (8 bitů, 8000 Hz) a přehrává je při událostech:
  - pravé tlačítko: vždycky hlasité **"GO BACK"** (`goback2.s`),
  - klik na odkaz a přechod na další stránku v řadě: `ok.s`,
  - zaškrtávátka na stránce `setup`: `ok.s`, u některých `blbce2.s`,
  - potvrzení nastavení ("OK, můžeme začít"): `samozre2.s` ("samozřejmě"),
  - konec programu: `tojecel2.s` ("to je celé"?), pak obrazovka ztmavne.
  Náraz scrollu na začátek nebo konec stránky v čísle 2 žádný zvuk nemá.
- **Jiná stránka `setup` a opačný význam nastavení.** Číslo 1 má 5 zaškrtávátek ve dvou dvojicích
  (řada stránek / menu, ptát se / neptat) a "OK" projde jen při správné kombinaci; na začátku jsou
  všechna prázdná. Číslo 2 má 4 zaškrtávátka, která rovnou přepínají jednotlivé volby: plynulý
  scroll do stran (oprava trhání), "dáváš přednost řadě stránek před menu?", "příště setup vynechat",
  a "OK, můžeme začít". Bit pro režim prohlížení má v čísle 2 opačný význam než v čísle 1
  (zapnutý = řada stránek). Zaškrtávátka vypadají v obou číslech stejně: azurový čtvereček 12x16,
  zaškrtnutý s červenou fajfkou.
- Program je větší a všechny proměnné jsou jinde (datový segment, stav stránky, paleta, seznam
  stránek). Emulátor si je teď hledá sám podle vzorů v kódu.
- Za daty je na konci souboru ještě kus navíc (asi 2,5 kB). Začátek dat se proto musí počítat
  od konce programu, ne od konce souboru.

## Číslo 3 (prosinec 1994) - velký skok k Machině

- **Data ve dvou souborech.** Tabulka souborů má druhou část pro obrázky v `PARENI03.DAT` (1 MB);
  bajt, který byl dřív vždy nula, teď říká, ve kterém souboru data jsou.
- **Nová hlavička stránky (18 znaků)**, přesně ta, kterou později Machina převádí jako "verzi 43":
  počet řádků, typ přechodu barev, **písmeno textury** (`a`, `b`, `z`), viditelná pozice, počet
  tabulátorů a příznaky.
- **Jiná základní paleta:** zelená (40,60,28) a červená (63,35,35) jsou oproti číslům 1 a 2 jiné.
- **22 stylů nadpisů (A až V)** a mezi nimi úplně nové efekty, které pracují s pozadím:
  písmo **vyražené do textury** (`|O`, třeba nadpis "Úvodník"), vyryté, jen stín okraje a podobně.
- **Font Bard** pro menší nadpisy a tlačítka menu (`|c-`, `\x7Fc-`) je přímo v programu a kreslí se
  (na `games` ověřeno na pixel) jen dvěma barvami. Tabulky stylů nepoužívá: písmo má barvu
  "pořadí písmene + 1" (`c` = 3, `r` = 18) a pod každým pixelem, pod kterým je volno, je jednopixelový
  "odlesk" barvou o jedna vyšší. Žádné stínování od okraje (to by tenké písmo
  ztmavilo do nečitelna).
  Ozdobná velká písmena Bardu (T, S, C...) mají kudrlinky hluboko pod účařím a kreslí se celá.
  Ocásky a kudrlinky se kreslí celé (dřívější "umazávání" byla chyba emulátoru).
- **Vodorovné čáry** (`─`) jsou silné 2 body (v číslech 1 a 2 jeden).
- **Začátek čísla:** čísla 1 a 2 začínají úvodem `presents` ("ti zlatí hoši z Infimy uvádějí"),
  pak titulkou; číslo 3 začíná rovnou titulním obrázkem (`title`, PAŘENIŠTĚ III na Mount Rushmore)
  a kliknutím se jde do obsahu (`menu`).
- **Jen menu, žádná "řada stránek".** Odkazy jsou v paměti jako obdélníky (x1, y1, x2, y2) s cílem.
- **Myš hlásí i uvolnění tlačítek** a prostřední tlačítko otevírá vlastní nabídku.
- Program při startu hledá i `PARENI02.EXE`, spouští jiný program (`int 21h/4Bh`) a vypíše hlášku
  "A propo, jestli ti to tady úplně náhodou zatuhlo, napiš do tohodle EXAče na adresu 0".
- **Zvuky** jsou `*.raw` (zhruba 16000 Hz, stejná nahrávka "go back" jako v čísle 2, jen s dvojnásobným
  vzorkováním): pravé tlačítko `goback`, odkaz `yessir`, nabídka prostředního tlačítka `ufodoors`
  (a v ní `blbce` / `acknowle`), závěrečná animace `warning` a náhodné `shoot`.
- **Zvuk nárazu scrollu na horní nebo dolní okraj stránky v číslech 1 až 4 není** (Rust verze ho
  přesto hraje jako pocta Machině, viz `formaty.md`) (ověřeno v kódu
  scrollu všech tří přehrávačů, na kraji se jen zastaví). Kovový úder, který si čtenáři pamatují,
  bude z pozdějších čísel nebo z Machiny (`!naraz.iff`).
- **Tři textury pozadí podle písmena v hlavičce stránky** (generují se jednou za běh a drží v EMS):
  - `a` (33 stránek): jako v číslech 1 a 2 ji kreslí světlé a tmavé "stopy", ale světlé stopy už nechodí
    náhodně: jdou po zatáčející dráze (krok `cos(úhel) * 40` vodorovně a `sin(úhel) * 30` svisle, úhel
    roste o 0,2 s každým krokem). Odtud ty dlouhé šikmé červené pruhy, které v Rustu dřív chyběly.
    Počítá se v reálných číslech Borland Pascalu, tady obyčejným `f64`.
  - `b` (13 stránek, např. `uvodnik`, `apogee`): bez náhody, pokaždé stejná. Měkké svislé vlnky
    (ukazatel jde řádek po řádku dolů, podle lichosti bajtu uhýbá doprava a kudy projde, tam zesvětlí,
    pak se vše 4x zprůměruje se sousedem). Ověřeno na bajt proti emulaci.
  - `z` (jen závěrečná stránka `konec`): jednobarevné pozadí.
  Řádek stránky bere řádek textury o 16 níž než v číslech 1 a 2.
- **Zesvětlení pozadí na stránku.** Dvanáctý znak hlavičky (0-9) přechod pozadí zesvětlí:
  každá složka barvy krát `(k + 7) / 7`, nejvýš 63. `title` má 0, `menu` 3, `uvodnik` 6, `doom4` 9.
  Bez toho bylo pozadí v Rustu znatelně tmavší než v originále. Vzorce přechodů samotné jsou stejné
  jako v čísle 2.
- **Stránka je o 2 řádky kratší**, než říká hlavička (`games` 90 -> 88). Co přeteče, není vidět;
  na `games` tak dole uřízne obrázek.
- **Obrázek s tečkou** (`~.ukm04.x`) je v polovičním měřítku: poloviční šířka a výška se nezdvojuje.

## Číslo 4 (únor 1995) - obrázky komprimované, fotka místo pozadí

Rozpracováno. Co je zatím zjištěné a hotové:

- **Skoro všechno je v `PARENI04.DAT` (2 MB)**, EXE má jen 638 kB. Tabulka souborů má stejný formát
  jako číslo 3; stránky, zvuky a pár velkých obrázků jsou v EXE, zbytek obrázků v DAT.
- **Obrázky jsou komprimované** (přípona `.x`, ale bez hlavičky formátu X z Machiny, rozměry a paleta
  jsou dál v tabulce). Jednoduché RLE: bajt 1 a za ním `n` a barva = barva (n - 1)x, bajt 2 a `n`
  a barva = barva (n + 255)x, jiný bajt je přímo pixel. U pěti obrázků data dojdou o něco dřív,
  zbytek zůstane prázdný.
- **Fotografie přes celou stránku místo textury**: titulka má jako první položku obrázek
  `landing.x` 640x480 (západ slunce nad mořem, vznášedlo), text se kreslí přes něj. Žádná nová
  funkce enginu, jen obrázek širší než stránka, který se ořízne na 512 bodů.
- **Barvy textu jsou jednobarevné, bez stínu**, stejně jako v čísle 3. Tabulky barev jsou stejné
  jako v čísle 3, jen za nimi chybí ukončovací nula (Rust dřív načetl i bajty za tabulkou a text
  pak vycházel černý).
- **Zesvětlení pozadí je jiné:** `(k + 5) / 7` místo `(k + 7) / 7` (stránka bez zesvětlení je tedy
  o něco tmavší). Rust si konstantu čte přímo z kódu přehrávače.
- **Barva vodorovných čar a rámečků** začíná na každé stránce tyrkysovou (24) a znak rámečku `│` ji
  přepne na aktuální barvu textu. Obsah čísla 4 má před rámečkem `` `d ``, proto má bílé čáry.
  (Kód je stejný i v čísle 3, jen ho tam žádná stránka nevyužila.)
- **Tlačítka obsahu** jsou Bard stylem `r` (bílá ve 2. jasu, odlesk ve 3.). Napůl umazané nadpisy, které jsem dřív viděl v emulaci, byla chyba
  emulátoru (program mapuje stejnou EMS stránku do dvou oken a emulátor to neuměl); originál
  kreslí všechna tlačítka celá.
- Hraje hudbu S3M (`BACKGROU.S3M`, "Background for P4") a setup je pod prostředním tlačítkem; zatím
  neřešeno.

## Číslo 5 (září 1995) - konec vlastních přehrávačů, číslo pro Deus ex Machina

Rozbor zatím bez vykreslování:

- **Jen datový archiv `PAR05.DM`** (2,7 MB, projekt "Pařeniště 05", popisek "P5", verze 38).
  Žádný `PARENI05.EXE`: číslo se spouštělo v enginu Deus ex Machina. Pravdou pro vzhled je tedy
  kód Machiny (máme zdroják 3.52), ne kód přehrávače jako u čísel 1-4.
- **Stránky mají formát čísel 3 a 4** (18znaková hlavička, sloupce `^`, nadpisy `|`, tlačítka),
  Machina je při načtení převádí (`DMTEXT.PAS`, `TransPageHeader`). Převodník potvrzuje i dvě
  věci, které jsem u čísel 3-4 našel měřením: výška stránky `16 * (řádky - 2)` a písmeno textury
  v 5. znaku. Dvanáctý znak Machina čte jako počet tabulátorů (přehrávače č. 3-4 ho braly jako
  zesvětlení pozadí), třináctý jsou příznaky.
- **Každá stránka má vlastní paletu** (příznak 4, `f_vlastni_pal`): druhý řádek stránky je paleta
  barev 1-40 (základní barvy a přechod pozadí), bajty `znak - 32` po R, G, B (`DMBITMAP.PAS`,
  `SetPackedColorsToPackedPal`). Přechody a zesvětlení se tedy už nepočítají, jsou v datech.
- **Hlavičky stránek** `klíč:hodnota`: `mus:` hudba ke stránce (`PAR051.S3M`, `PAR052.S3M`),
  `ank:` anketa.
- **Obrázky** jsou celé soubory formátu X Machiny (s vlastní hlavičkou a paletou), rozměr může
  být v odkazu: `~nocnav7.x(640,400)`.
- **Tlačítka v menu** jsou `a-Úvodník` (dřív `\x7F` + písmeno).
- Další soubor: `DARK.SID` (neznámý, ověřit).

## Stav shody s originálem

Měřeno po pixelech (`tools/par94cmp2.py`): pixel sedí, když se barva liší nejvýš o 6. U stránek
s náhodnou texturou se pozadí porovnává jen tvarem (obě barvy z přechodu pozadí).

| Stránka | Shoda |
|---|---|
| č. 1 úvod (`presents`) | 99,8 % |
| č. 1 menu (`mainmenu`) | 98,3 % |
| č. 1 titulka (`mainpage`) | 98,2 % |
| č. 1 Al-Qadim | 92,5 % |
| č. 2 úvod (`presents`) | 99,8 % |
| č. 2 menu (`mainmenu`) | 99,0 % |
| č. 2 titulka (`mainpage`) | 98,6 % |
| č. 3 obsah (`menu`) | 100 % |
| č. 3 Apogee | 99,6 % |
| č. 3 novinky (`news`) | 99,5 % |
| č. 3 úvodník | 99,2 % |
| č. 3 titulka | 99,0 % |
| č. 3 recenze (`games`) | 99,5 % |
| č. 4 obsah (`menu`) | 99,8 % |
| č. 4 úvodník | 98,8 % |
| č. 4 titulka | 98,1 % |

## Paleta obrázků: originál ji přepínal, my kreslíme každý obrázek správně (5. 12. 2026)

Při testování se ukázalo, že na stránkách s více obrázky (třeba recenze Retribution, č. 4 `retrib`) má
první obrázek správné barvy a další rozbité. Můj první závěr "originál to dělá stejně" byl
**chybný**: emulátor zápisy do VGA DAC (porty `0x3C8`/`0x3C9`) vůbec nesledoval a polohu
stránky jsem v emulaci přepisoval přímo, bez průchodu rutinou scrollu.

Co přehrávač č. 4 skutečně dělá (z kódu):
- Při sestavení stránky si pro každý obrázek uloží dvě hranice: horní okraj - 464 (obrázek
  začíná vjíždět zespodu) a spodní okraj (vjíždí shora), tabulky `0x8e49` a `0x8e57`.
- Při každém posunu (`0x8840`..) porovná starou a novou polohu: když posun hranici překročí,
  zavolá `0x626e` s číslem obrázku. Ta zapíše jeho horní barvy (`colors` barev od 256 - colors)
  do DAC (`rep outsb`) i do tabulky palety v paměti.
- Viděný obrázek měl tedy v originále vždy své barvy. Rozbitý byl jen předchozí, dokud byl
  ještě na obrazovce; to byl ústupek jediné palety 256 barev.

Rust verze kreslí v plných barvách, takže každý obrázek má svou paletu natrvalo, i když jsou
na obrazovce dva (`ImagePalettes::PerImage`, `Layout::image`): společný základ dolních barev
stránky a nad ním horní barvy obrázku, tedy přesně to, co originál pošle do DAC. Změnilo se
přesně 44 stránek, které mají dva a více obrázků (otisky přepsány); první obrázek je beze změny.

Výpisy emulace mají celou stránku v paletě po otevření (paleta prvního obrázku). Porovnání
`tools/re/all.sh` proto vypisuje Rust stránku stejně (`PARENISTE_PALETA_PRI_OTEVRENI=1`,
`ImagePalettes::AsOpened`); skóre zůstala beze změny. Emulátor nově zápisy do DAC zaznamenává
(`Emu.dac`, `dac_writes`).
