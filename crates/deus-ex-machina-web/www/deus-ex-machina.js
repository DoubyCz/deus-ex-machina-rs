// Deus ex Machina RS jako komponenta stránky (Web Component): prohlížeč diskmagů pro engine
// Deus ex Machina (zatím otestováno na číslech 1-4 Pařeniště).
//
// Použití:
//   <script type="module" src="deus-ex-machina.js"></script>
//   <deus-ex-machina src="data/PAR03/PARENI03.EXE"></deus-ex-machina>
//
// Ovládání: myš (odkazy, pravé tlačítko zpět), kolečko a touchpad, šipky; na dotykovém
// displeji klepnutí = klik, tah nahoru a dolů = scroll, swipe vlevo i vpravo = krok zpět.
//
// Atributy:
//   src        cesta k EXE čísla (povinné; změna = otevře jiné číslo)
//   dat        cesta k .DAT (nepovinné; jinak se zkusí stejné jméno s příponou .DAT)
//   efekty     nepovinné; "vyp" = bez paralaxy a animovaných přechodů (výchozí zapnuto).
//              Komponenta vlastní nastavení nemá: webmaster si může udělat vlastní
//              přepínač mimo ni a měnit tento atribut.
//   celaobrazovka  "vyp" = skrýt tlačítko celé obrazovky (vpravo nahoře)
//
// Komponenta se zobrazí na místě ve stránce; tlačítkem vpravo nahoře (nebo metodou
// `celaObrazovka()`) jde přes celou obrazovku, zpět tlačítkem nebo klávesou Esc.
// Události: `stranka` (detail = jméno stránky) při změně stránky, `chyba` (detail = text).
// Velikost: podle prvku (výchozí šířka 100 %, poměr 4:3); obraz vyplní celou plochu prvku.
// WASM se načte ze složky `pkg/` vedle tohoto souboru.

// verze v adrese souboru (cache buster): kazda verze ma pro prohlizec novou adresu, server muze
// soubory cachovat dlouho (doplni `tools/web.sh` z Cargo.toml)
import init, { Web } from './pkg/deus_ex_machina_web.js?v=__VERZE__';

let wasm = null;
const WASM = new URL('./pkg/deus_ex_machina_web_bg.wasm?v=__VERZE__', import.meta.url);

// stazeni souboru s prubehem: `prubeh(stazeno, celkem)`; celkem = 0, kdyz ho server nehlasi
// stazeni souboru s prubehem; chyba = vyjimka s adresou a duvodem (nikdy tise)
class Chybi extends Error {}
async function stahni(url, prubeh) {
  let r;
  try {
    r = await fetch(url);
  } catch {
    throw new Error(`${url} se nepodařilo stáhnout (síť nebo CORS)`);
  }
  if (!r.ok) throw new Chybi(`${url} nenalezeno (HTTP ${r.status})`);
  const celkem = Number(r.headers.get('content-length')) || 0;
  if (!r.body) return new Uint8Array(await r.arrayBuffer());
  const kusy = [];
  let stazeno = 0;
  for (const reader = r.body.getReader(); ;) {
    const { done, value } = await reader.read();
    if (done) break;
    kusy.push(value);
    stazeno += value.length;
    prubeh(stazeno, celkem);
  }
  const out = new Uint8Array(stazeno);
  let o = 0;
  for (const k of kusy) { out.set(k, o); o += k.length; }
  prubeh(stazeno, stazeno);
  return out;
}
const vypnuto = v => v != null && /^(vyp|off|false|0|ne)$/i.test(v.trim());

// zvuk: prohlizec ho pusti az po akci uzivatele, proto se vystup otevre pri prvnim kliku/klavese
let audio = null;
const zvuk = () => {
  audio ??= new AudioContext({ latencyHint: 'interactive' });
  if (audio.state === 'suspended') audio.resume();
  return audio;
};

class DeusExMachina extends HTMLElement {
  static observedAttributes = ['src', 'dat', 'efekty', 'celaobrazovka'];

  constructor() {
    super();
    const root = this.attachShadow({ mode: 'open' });
    root.innerHTML = `<style>
      :host { display: block; position: relative; width: 100%; aspect-ratio: 4 / 3; background: #000; outline: none; }
      :host(:fullscreen) { width: 100vw; height: 100vh; aspect-ratio: auto; }
      canvas { display: block; width: 100%; height: 100%; cursor: none; touch-action: none; }
      .stav { position: absolute; inset: 0; display: flex; flex-direction: column; align-items: center;
              justify-content: center; gap: 10px; color: #ccc; font: 14px sans-serif; pointer-events: none; }
      .stav:empty { display: none; }
      .stav.chyba { color: #ff9a8a; padding: 0 10%; text-align: center; line-height: 1.5; overflow-wrap: anywhere; }
      .pruh { width: min(60%, 320px); height: 6px; border-radius: 3px; background: rgba(255, 255, 255, 0.15); overflow: hidden; }
      .pruh i { display: block; height: 100%; width: 0; background: #e0a000; transition: width 0.1s; }
      .autor { margin-top: 14px; font-size: 12px; color: #888; text-align: center; line-height: 1.6; }
      .autor b { color: #bbb; }
      .autor a { color: #e0a000; pointer-events: auto; }
      button { position: absolute; right: 10px; top: 10px; display: flex; align-items: center; gap: 8px;
               padding: 7px 12px 7px 10px; border: 1px solid rgba(255, 255, 255, 0.55); border-radius: 6px;
               background: rgba(0, 0, 0, 0.7); color: #fff; font: 600 14px/1 sans-serif; cursor: pointer;
               box-shadow: 0 2px 8px rgba(0, 0, 0, 0.5); opacity: 0.9; transition: opacity 0.15s, background 0.15s; }
      button:hover, button:focus-visible { opacity: 1; background: rgba(0, 0, 0, 0.88); }
      button svg { display: block; width: 20px; height: 20px; flex: none; }
      button.jen-ikona { padding: 7px; }
      /* na cele obrazovce jen kdyz je mys v pravem hornim rohu (petina sirky a vysky) */
      /* po zapnuti cele obrazovky 3 s videt (.uvod), pak pomalu zmizi */
      :host(:fullscreen) button { opacity: 0; pointer-events: none; transition: opacity 0.8s; }
      :host(:fullscreen) button.v-rohu, :host(:fullscreen) button.uvod, :host(:fullscreen) button:hover,
      :host(:fullscreen) button:focus-visible { opacity: 1; pointer-events: auto; transition: opacity 0.15s; }
      :host([celaobrazovka="vyp"]) button { display: none; }
    </style><canvas></canvas><div class="stav"></div>
    <button type="button" part="celaobrazovka" title="Celá obrazovka" aria-label="Celá obrazovka"></button>`;
    this.tlacitko = root.querySelector('button');
    this.tlacitko.addEventListener('click', e => { e.stopPropagation(); this.celaObrazovka(); });
    this.tlacitko.addEventListener('mousedown', e => e.stopPropagation());
    document.addEventListener('fullscreenchange', () => this.ikona());
    this.ikona();
    this.platno = root.querySelector('canvas');
    this.ctx = this.platno.getContext('2d');
    this.stav = root.querySelector('div');
    this.web = null;
    this.dirty = true;
    this.page = '';
    this.loading = 0;
  }

  connectedCallback() {
    if (!this.hasAttribute('tabindex')) this.tabIndex = 0;
    const p = this.platno;
    p.addEventListener('mousemove', e => { this.web?.mouse(e.offsetX, e.offsetY); this.dirty = true; this.roh(e); });
    p.addEventListener('mouseleave', () => { this.web?.mouse(undefined, undefined); this.dirty = true; this.roh(null); });
    p.addEventListener('mousedown', e => { zvuk(); this.focus(); this.web?.click(e.button, performance.now()); this.dirty = true; });
    p.addEventListener('contextmenu', e => e.preventDefault());
    // dotyk (mobil): klepnuti = klik, tah nahoru/dolu = scroll s dojezdem, swipe vlevo i vpravo =
    // krok zpet (jako prave tlacitko, ktere na dotykovem displeji neni)
    let t0 = null;
    const bod = t => { const r = p.getBoundingClientRect(); return [t.clientX - r.left, t.clientY - r.top]; };
    p.addEventListener('touchstart', e => {
      if (e.touches.length !== 1) { t0 = null; return; }
      e.preventDefault();
      zvuk();
      this.focus();
      const [x, y] = bod(e.touches[0]);
      t0 = { x, y, posledni: y, cas: performance.now(), osa: null };
    }, { passive: false });
    p.addEventListener('touchmove', e => {
      if (!t0 || e.touches.length !== 1) return;
      e.preventDefault();
      const [x, y] = bod(e.touches[0]);
      const dx = x - t0.x, dy = y - t0.y;
      // osa podle prvniho zretelneho pohybu: svisle = scroll, vodorovne = swipe
      if (!t0.osa && Math.hypot(dx, dy) > 10) t0.osa = Math.abs(dy) >= Math.abs(dx) ? 'y' : 'x';
      if (t0.osa === 'y') {
        this.web?.touch(y - t0.posledni, false);
        t0.posledni = y;
        this.dirty = true;
      }
    }, { passive: false });
    p.addEventListener('touchend', e => {
      if (!t0) return;
      e.preventDefault();
      const [x, y] = bod(e.changedTouches[0]);
      const dx = x - t0.x, dy = y - t0.y, dt = performance.now() - t0.cas;
      if (!t0.osa) {
        // klepnuti: poloha jen pro klik na odkaz, pak hned pryc (na dotykovem displeji
        // se kurzor nekresli a nespousti ani scrollovaci zony u okraju, ty jsou pro mys)
        this.web?.mouse(x, y);
        this.web?.click(0, performance.now());
        this.web?.mouse(undefined, undefined);
      } else if (t0.osa === 'x' && Math.abs(dx) > 60 && Math.abs(dx) > 1.5 * Math.abs(dy) && dt < 800) {
        this.web?.click(2, performance.now());
      } else if (t0.osa === 'y') {
        this.web?.touch(0, true);
      }
      t0 = null;
      this.dirty = true;
    }, { passive: false });
    p.addEventListener('touchcancel', () => { if (t0?.osa === 'y') this.web?.touch(0, true); t0 = null; });
    p.addEventListener('wheel', e => { e.preventDefault(); this.web?.wheel(e.deltaY, e.deltaMode === 1); this.dirty = true; }, { passive: false });
    const key = pressed => e => {
      // krok zpet (jako prave tlacitko, zvetseny obrazek nejdriv zavre): Esc, Backspace,
      // Alt+sipka vlevo (tu prohlizeci bereme, jinak by odesel z cele stranky webu);
      // na cele obrazovce si Esc bere prohlizec na jeji ukonceni
      if (e.key === 'Escape' || e.key === 'Backspace' || (e.key === 'ArrowLeft' && e.altKey)) {
        e.preventDefault();
        if (pressed && !e.repeat) {
          zvuk();
          this.web?.click(2, performance.now());
          this.dirty = true;
        }
        return;
      }
      if (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return;
      e.preventDefault();
      zvuk();
      this.web?.key(e.key === 'ArrowDown', pressed);
      this.dirty = true;
    };
    this.addEventListener('keydown', key(true));
    this.addEventListener('keyup', key(false));
    this.observer = new ResizeObserver(() => this.velikost());
    this.observer.observe(this);
    this.running = true;
    requestAnimationFrame(() => this.snimek());
    this.otevri();
  }

  // prepnout celou obrazovku (tlacitko vpravo nahore; zpet i klavesou Esc)
  celaObrazovka() {
    if (document.fullscreenElement === this) document.exitFullscreen();
    else this.requestFullscreen?.().catch(e => this.dispatchEvent(new CustomEvent('chyba', { detail: String(e) })));
  }

  // na cele obrazovce ukazat tlacitko zpet, jen kdyz je mys v pravem hornim rohu
  roh(e) {
    const p = this.platno;
    const v = !!e && e.offsetX > p.clientWidth * 0.8 && e.offsetY < p.clientHeight * 0.2;
    this.tlacitko.classList.toggle('v-rohu', v);
  }

  ikona() {
    const cela = document.fullscreenElement === this;
    const s = 'fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"';
    // ven: rohy smerem ven, zpet: rohy smerem dovnitr
    const d = cela
      ? 'M9 3v6H3M15 3v6h6M9 21v-6H3M15 21v-6h6'
      : 'M3 9V3h6M21 9V3h-6M3 15v6h6M21 15v6h-6';
    // na celou obrazovku s popiskem, zpet jen ikona (popis v `title`)
    const popis = cela ? '' : '<span>Celá obrazovka</span>';
    this.tlacitko.innerHTML = `<svg viewBox="0 0 24 24" ${s}><path d="${d}"/></svg>${popis}`;
    this.tlacitko.classList.toggle('jen-ikona', cela);
    // po zapnuti cele obrazovky tlacitko zpet 3 s ukazat, pak zmizi (zustane jen roh)
    clearTimeout(this.uvodCas);
    this.tlacitko.classList.toggle('uvod', cela);
    if (cela) this.uvodCas = setTimeout(() => this.tlacitko.classList.remove('uvod'), 3000);
    this.tlacitko.title = cela ? 'Zpět do stránky (Esc)' : 'Celá obrazovka';
    this.tlacitko.setAttribute('aria-label', this.tlacitko.title);
    if (this.isConnected) this.focus();
  }

  disconnectedCallback() {
    this.running = false;
    this.observer?.disconnect();
    this.web?.free();
    this.web = null;
  }

  attributeChangedCallback(name) {
    // pocatecni atributy prijdou jeste pred connectedCallback (i u prvku, ktery uz ve strance je
    // a skript ho jen povysi); ten cislo otevre sam, jinak by se EXE a DAT stahovaly dvakrat
    if (!this.running) return;
    if (name === 'src' || name === 'dat') this.otevri();
    else this.nastaveni();
  }

  nastaveni() {
    if (!this.web) return;
    // paralaxa pozadi a animovane prechody stranek spolecne (jako polozka MiniHelpu na Linuxu)
    const on = !vypnuto(this.getAttribute('efekty'));
    this.web.set_parallax(on ? 0.5 : -1);
    this.web.set_crossfade(on);
  }

  async otevri() {
    const src = this.getAttribute('src');
    const id = ++this.loading;
    this.stav.classList.remove('chyba');
    if (!src) {
      this.stav.textContent = 'Diskmag nejde otevřít: chybí atribut src (cesta k EXE souboru čísla).';
      this.stav.classList.add('chyba');
      return;
    }
    // ukazatel nacitani: na webu se stahuje WASM (1,6 MB) a data cisla, zpracovani je rychle
    this.stav.innerHTML = '<span>Načítám diskmag…</span><div class="pruh"><i></i></div>'
      + '<div class="autor"><b>Deus ex Machina RS</b>, reimplementace originálního enginu Deus ex Machina<br>'
      + 'od Štěpána Hrbka v jazyce Rust<br>'
      + 'autor Jiří Doubravský, <a href="https://github.com/DoubyCz/deus-ex-machina-rs" target="_blank" rel="noopener">github.com/DoubyCz/deus-ex-machina-rs</a></div>';
    const pruh = this.stav.querySelector('i');
    const text = this.stav.querySelector('span');
    const stav = new Map();
    const prubeh = klic => (stazeno, celkem) => {
      stav.set(klic, [stazeno, celkem]);
      let s = 0, c = 0;
      for (const [a, b] of stav.values()) { s += a; c += Math.max(a, b); }
      const pct = c ? Math.min(100, Math.round(s * 100 / c)) : 0;
      pruh.style.width = `${pct}%`;
      text.textContent = `Načítám diskmag… ${pct} %`;
    };
    try {
      const datUrl = this.getAttribute('dat') ?? src.replace(/\.exe$/i, '.DAT');
      let datChyba = null;
      const [, exe, dat] = await Promise.all([
        wasm ? null : (wasm = stahni(WASM, prubeh('wasm')).then(b => init({ module_or_path: b }))
          .catch(e => { wasm = null; throw e; })),
        stahni(src, prubeh('exe')),
        // .DAT ma jen nektera cisla: odvozena adresa smi chybet (jadro pak overi, jestli ho cislo
        // nepotrebuje), zadana atributem `dat` ne
        stahni(datUrl, prubeh('dat')).catch(e => {
          if (e instanceof Chybi && !this.hasAttribute('dat')) { datChyba = e.message; return null; }
          throw e;
        }),
      ]);
      await wasm;
      if (id !== this.loading) return;
      this.web?.free();
      this.web = null;
      this.buffers = [];
      try {
        this.web = new Web(exe, dat ?? undefined, (Math.random() * 2 ** 32) >>> 0, performance.now());
      } catch (e) {
        // chyba z jadra (retezec): ke ktere adrese patri
        const duvod = String(e.message ?? e);
        throw new Error(duvod.includes('.DAT') ? `${duvod}: ${datChyba ?? datUrl}` : `${src}: ${duvod}`);
      }
      this.nastaveni();
      this.velikost();
      this.stav.innerHTML = '';
    } catch (e) {
      this.stav.textContent = `Diskmag nejde otevřít: ${e.message ?? e}`;
      this.stav.classList.add('chyba');
      console.error('deus-ex-machina:', e);
      this.dispatchEvent(new CustomEvent('chyba', { detail: String(e.message ?? e) }));
    }
  }

  // puvodni zvuky (klik, zpet, konec, naraz na okraj) z jadra pres Web Audio
  zvuky() {
    const s = this.web.take_sounds();
    if (!s.length || !audio) return;
    for (let i = 0; i < s.length; i += 2) {
      const id = s[i];
      let b = this.buffers[id];
      if (!b) {
        const data = this.web.sound_data(id);
        if (!data.length) continue;
        b = this.buffers[id] = audio.createBuffer(1, data.length, this.web.sound_rate(id));
        b.copyToChannel(data, 0);
      }
      const src = audio.createBufferSource();
      const gain = audio.createGain();
      gain.gain.value = s[i + 1];
      src.buffer = b;
      src.connect(gain).connect(audio.destination);
      src.start();
    }
  }

  velikost() {
    const w = Math.max(1, Math.round(this.platno.clientWidth));
    const h = Math.max(1, Math.round(this.platno.clientHeight));
    this.platno.width = w;
    this.platno.height = h;
    this.web?.resize(w, h);
    this.dirty = true;
  }

  // kreslí se jen když se něco hýbe (šetří baterii)
  async snimek() {
    if (!this.running) return;
    if (this.web && (this.dirty || this.web.active())) {
      const ptr = this.web.render(performance.now());
      const mem = (await wasm).memory.buffer;
      const px = new Uint8ClampedArray(mem, ptr, this.web.frame_len());
      this.ctx.putImageData(new ImageData(px, this.platno.width, this.platno.height), 0, 0);
      this.dirty = false;
      this.zvuky();
      const page = this.web.page_name();
      if (page !== this.page) {
        this.page = page;
        this.dispatchEvent(new CustomEvent('stranka', { detail: page }));
      }
    }
    requestAnimationFrame(() => this.snimek());
  }
}

customElements.define('deus-ex-machina', DeusExMachina);
