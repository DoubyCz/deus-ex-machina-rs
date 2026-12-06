# Pařeniště na webu: komponenta `<deus-ex-machina>`

Webová verze je samostatná komponenta stránky (Web Component). Implementátor (například admin
webu se starými hrami a časopisy) do stránky vloží skript a prvek s cestou k datům konkrétního
čísla. Komponenta se zobrazí na tom místě stránky a tlačítkem vpravo nahoře jde přes celou
obrazovku. Zpět klávesou Esc, nebo tlačítkem vpravo nahoře: po zapnutí celé obrazovky je
vidět 3 sekundy, pak zmizí a ukáže se znovu po najetí myší do pravého horního rohu:

```html
<script type="module" src="deus-ex-machina/deus-ex-machina.js?v=0.4.8"></script>
<deus-ex-machina src="data/PAR03/PARENI03.EXE"></deus-ex-machina>
```

## Chyby
Když číslo nejde otevřít, komponenta to napíše na svou plochu i do konzole prohlížeče
a vyvolá událost `chyba` (text v `detail`): chybějící atribut `src`, soubor nenalezen (s adresou
a HTTP stavem), soubor není EXE diskmagu, číslo potřebuje `.DAT` a ten chybí nebo je kratší.
`.DAT` má jen část čísel (Pařeniště 3 a 4): když není zadaný atributem `dat`, zkusí se stejné jméno
s příponou `.DAT` a jeho chybění vadí jen číslu, které ho potřebuje.

Na webu se číslo neptá na nastavení (stránka `setup`): volba se nikam neuloží a původní,
nikdy nespuštěné EXE by se ptalo při každé návštěvě. Začíná se jako po nastavení, u čísel 1 a 2
úvodem `presents`.

## Nová verze a cache prohlížečů
Servery často posílají JS a WASM s dlouhou platností cache. Aby návštěvníci po nasazení nové
verze nedostali starou, má adresa skriptu v HTML číslo verze: `deus-ex-machina.js?v=0.4.8`.
Při nasazení nové verze ho změňte. Komponenta si stejné číslo připojí i k WASM a pomocnému
skriptu sama.

## Co nahrát na server
Balíček `target/web/deus-ex-machina-web.zip` (vyrobí ho `tools/web.sh --jen`), obsahuje:
- `deus-ex-machina.js` (komponenta),
- `pkg/deus_ex_machina_web.js` a `pkg/deus_ex_machina_web_bg.wasm` (WASM, 1,6 MB, z toho 1,5 MB písma Machiny),
- `NAVOD.md` (tento návod).

Komponenta načítá `pkg/` vedle sebe, takže stačí zachovat tuto strukturu. Data čísla (EXE a
případně `.DAT`) leží kdekoli, kam ukazuje `src`. Server musí posílat `.wasm` jako
`application/wasm` (běžné servery to dělají).

## Atributy
| Atribut | Význam |
|---|---|
| `src` | cesta k EXE čísla (povinné); změna atributu otevře jiné číslo |
| `dat` | cesta k `.DAT` (nepovinné; jinak se zkusí stejné jméno s příponou `.DAT`) |
| `efekty` | nepovinné; `vyp` = bez paralaxy pozadí a animovaných přechodů stránek (výchozí obojí zapnuto) |
| `celaobrazovka` | `vyp` = skrýt tlačítko celé obrazovky |

Metoda `prvek.celaObrazovka()` přepne celou obrazovku i z vlastního tlačítka stránky.
Tlačítko jde stylovat přes `deus-ex-machina::part(celaobrazovka)`.

Komponenta nemá vlastní menu nastavení. Kdo chce návštěvníkům nabídnout vypnutí efektů,
udělá si vlastní přepínač ve stránce a mění atribut `efekty`:

```html
<label><input type="checkbox" checked
  onchange="document.querySelector('deus-ex-machina').setAttribute('efekty', this.checked ? 'zap' : 'vyp')">
  Paralaxa a animované přechody</label>
```

## Spuštění až na kliknutí (doporučeno)
Prohlížeč se nemusí načítat hned se stránkou. Například náhled titulky může mít tlačítko
"Spustit diskmag": po kliknutí se komponenta načte (1,6 MB), vloží místo galerie screenshotů
a stránka na ni plynule sjede. Kdo diskmag nespustí, nic navíc nestahuje.

```html
<a href="#prohlizec" class="nahled" data-dm-start>
  <img src="obalka.gif" alt="Pařeniště 3"><span class="spustit">▶ Spustit diskmag</span>
</a>
...
<div id="prohlizec"></div>
<div class="galerie">... screenshoty stránek ...</div>

<style>
  .nahled { position: relative; display: block; }
  .spustit { position: absolute; left: 50%; top: 50%; transform: translate(-50%, -50%);
    padding: 10px 16px; border-radius: 6px; background: rgba(0, 0, 0, 0.75); color: #fff;
    opacity: 0; transition: opacity 0.15s; pointer-events: none; }
  .nahled:hover .spustit { opacity: 1; }
</style>
<script type="module">
document.querySelector('[data-dm-start]').addEventListener('click', async e => {
  e.preventDefault();
  const misto = document.getElementById('prohlizec');
  let p = misto.querySelector('deus-ex-machina');
  if (!p) {
    await import('/deus-ex-machina/deus-ex-machina.js');
    p = document.createElement('deus-ex-machina');
    p.setAttribute('src', '/data/pareniste/PAR03/PARENI03.EXE');
    misto.append(p);
    document.querySelector('.galerie')?.remove();
  }
  p.scrollIntoView({ behavior: 'smooth', block: 'center' });
  p.focus({ preventScroll: true });
});
</script>
```

## Načítání
Na webu chvíli trvá stažení (WASM 1,6 MB a data čísla 1-2 MB); zpracování je pak otázkou
milisekund. Komponenta mezitím ukazuje "Načítám diskmag… N %" s pruhem podle skutečně
stažených bajtů (WASM i data čísla dohromady). Pod pruhem je název prohlížeče (Deus ex Machina RS),
autor a odkaz na GitHub.

## Velikost
Prvek má výchozí šířku 100 % a poměr 4:3; přes celou obrazovku vyplní celý monitor. Na velmi
širokém displeji (mobil na šířku) se měřítko řídí šířkou: je vidět celá šířka stránky s úzkým
okrajem a méně řádků, zbytek se scrolluje. Jakákoli jiná velikost (CSS `width`, `height`,
`aspect-ratio: auto`) funguje: obraz vyplní celou plochu prvku stejně jako okno Linuxové verze
(široký prvek ukáže po stranách další část stránky, vysoký víc řádků).

## Události
- `stranka`: změnila se stránka, `event.detail` = jméno stránky,
- `chyba`: číslo se nepodařilo načíst, `event.detail` = popis.

## Ovládání
Myš (odkazy, pravé tlačítko zpět), kolečko a touchpad, scrollovací zóny u horního a dolního
okraje, šipky nahoru a dolů (prvek musí mít fokus; dostane ho kliknutím).

Klik (klepnutí) na obrázek ho animovaně zvětší přes celou plochu komponenty se zachovanými
proporcemi, zbytek ztmavne do černa. Zpět stejně jako krok zpět: klik, pravé tlačítko, swipe
nebo klávesa zpět.

Krok zpět z klávesnice: Esc, Backspace nebo Alt+šipka vlevo (tu komponenta prohlížeči bere,
takže neodejde z celé stránky webu). Na celé obrazovce si Esc bere prohlížeč na její ukončení.

Na dotykovém displeji (mobil, tablet): klepnutí = klik na odkaz, tah prstem nahoru a dolů =
scroll stránky (jde za prstem, po puštění dojíždí), swipe vlevo i vpravo = krok zpět. Kurzor
se na dotykovém displeji nekreslí a autoscroll u horního a dolního okraje (závisí na poloze
kurzoru) se nespouští. Stránku
webu kolem komponenty lze na mobilu posouvat tahem mimo komponentu.

## Zatím chybí
Zvuk, shell s výběrem čísel, MiniHelp. Snímek skládá CPU ve WASM (WebGPU je další krok).
