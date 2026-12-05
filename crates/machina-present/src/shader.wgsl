// Slozeni snimku pro okno: kazdy pixel okna spocita bod stranky stejne jako CPU cesta
// (`Viewer::draw_scaled`): bod obrazovky 360x464 = floor(x * 360 / vw), bod stranky = floor(... + scroll).
// Barvy se michaji v celych cislech 0..255 jako na CPU (vysledek bit po bitu stejny).

struct Params {
    // ox, oy, vw, vh: obdelnik obrazovky 4:3 v okne (pixely); stranka cisla vyplni cele okno
    viewport: vec4<f32>,
    // poloha scrollu v pevne radove carce 1/256 bodu stranky (vsechny polohy posunu: soucet
    // se zlomkem bodu obrazovky se pocita celociselne, presne jako na CPU, `point`)
    scroll: vec2<i32>,
    // logicka obrazovka (360x464 cislo, shell podle okna)
    screen: vec2<f32>,
    // kurzor v bodech obrazovky (mimo = daleko)
    cursor: vec2<f32>,
    // jas 0..256 (stmivani pri prechodu stranek bez prolinani): c * jas / 256
    brightness: f32,
    // 0 = stranka + pozadi + kurzor (vse stmivane)
    // 1 = jen prekryv (shell) + kurzor
    // 2 = stranka + pozadi (stmivane), nad tim prekryv (dialog) a kurzor (nestmivane)
    mode: u32,
    page_size: vec2<u32>,
    cursor_size: vec2<u32>,
    // poloha textury pozadi (= scroll; s paralaxou pomaleji, pri prolinani posunuta do strany)
    bg_scroll: vec2<i32>,
    // poloha druheho pozadi pri strankovem prolinani (stranka, ktera odjizdi nebo prijizdi)
    other_bg_scroll: vec2<i32>,
    // prolinani: x = vaha druheho pozadi 0..256, y = delka rozmazani (body), w = prolinani bezi
    sweep: vec4<i32>,
    // pruhlednost obsahu stranky 0..256 (prolinani: obsah mizi a objevuje se nad pozadim)
    content_alpha: i32,
    // vyplne do 112 bajtu (vec3 by se zarovnal na 16 a struktura by mela 128)
    _pad0: i32,
    _pad1: i32,
    _pad2: i32,
    // zvetseny obrazek: obdelnik na strance (x, y, w, h), obdelnik v okne (pixely),
    // x = ztmaveni zbytku 0..256, y = zvetseni bezi
    zoom_src: vec4<i32>,
    zoom_dst: vec4<i32>,
    zoom: vec4<i32>,
};

@group(0) @binding(0) var<uniform> p: Params;
// stranka, alfa 0 = pruhledne -> pozadi
@group(0) @binding(1) var page: texture_2d<f32>;
// textura pozadi 256x256, indexy palety
@group(0) @binding(2) var bgtex: texture_2d<u32>;
// paleta pozadi 256x1
@group(0) @binding(3) var pal: texture_2d<f32>;
// kurzor, alfa 0 = pruhledne
@group(0) @binding(4) var cursor: texture_2d<f32>;
// prekryv velikosti obrazovky (shell, dialog), alfa 0 = pruhledne
@group(0) @binding(5) var overlay: texture_2d<f32>;
// druhe pozadi a jeho paleta (strankove prolinani)
@group(0) @binding(6) var bgtex2: texture_2d<u32>;
@group(0) @binding(7) var pal2: texture_2d<f32>;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    // jeden trojuhelnik pres celou plochu
    let x = f32(i32(i & 1u) * 4 - 1);
    let y = f32(i32(i >> 1u) * 4 - 1);
    return vec4<f32>(x, y, 0.0, 1.0);
}

// bod stranky (nebo pozadi) pro bod obrazovky `si` + zlomek `rem / den` a polohu posunu `s`
// v 1/256 bodu: floor(si + rem/den + s/256) v celych cislech (presne jako CPU `fixed_point`)
fn point(si: vec2<i32>, rem: vec2<i32>, den: vec2<i32>, s: vec2<i32>) -> vec2<i32> {
    return si + (s >> vec2<u32>(8u)) + (rem * 256 + (s & vec2<i32>(255)) * den) / (den * 256);
}

fn ints(c: vec4<f32>) -> vec3<i32> {
    return vec3<i32>(round(c.rgb * 255.0));
}

// barva textury pozadi v bodu `bi` (jako `par94tex::at`: index (y*256 + x) & 0xFFFF)
fn bg_texel(bi: vec2<i32>, other: bool) -> vec3<i32> {
    let i = bitcast<u32>(bi.y * 256 + bi.x) & 0xFFFFu;
    let t = vec2<i32>(i32(i & 255u), i32(i >> 8u));
    if (other) {
        return ints(textureLoad(pal2, vec2<i32>(i32(textureLoad(bgtex2, t, 0).r), 0), 0));
    }
    return ints(textureLoad(pal, vec2<i32>(i32(textureLoad(bgtex, t, 0).r), 0), 0));
}

// pozadi s vodorovnym rozmazanim pohybu: prumer 8 vzorku pres `blur` bodu
fn bg_color(bi: vec2<i32>, other: bool, blur: i32) -> vec3<i32> {
    if (blur <= 0) {
        return bg_texel(bi, other);
    }
    var s = vec3<i32>(0);
    for (var i = 0; i < 8; i++) {
        s += bg_texel(bi + vec2<i32>((i * blur) / 8 - blur / 2, 0), other);
    }
    return s / 8;
}

// kurzor pres barvu `c` v bodu obrazovky `si`
fn with_cursor(c: vec3<i32>, si: vec2<i32>) -> vec3<i32> {
    let cs = si - vec2<i32>(p.cursor);
    if (cs.x >= 0 && cs.y >= 0 && u32(cs.x) < p.cursor_size.x && u32(cs.y) < p.cursor_size.y) {
        let cc = textureLoad(cursor, cs, 0);
        if (cc.a > 0.0) {
            return ints(cc);
        }
    }
    return c;
}

// stmivani stejnou celociselnou aritmetikou jako CPU: c * jas / 256
fn dim(c: vec3<i32>) -> vec3<i32> {
    return c * i32(p.brightness) / 256;
}

fn out(c: vec3<i32>) -> vec4<f32> {
    return vec4<f32>(vec3<f32>(c) / 255.0, 1.0);
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let w = vec2<i32>(floor(pos.xy) - p.viewport.xy);
    let den = vec2<i32>(p.viewport.zw);
    // stranka cisla vyplni cele okno (siroke okno: dalsi cast stranky a pozadi po stranach,
    // vysoke: vic radku pod obrazovkou); shell zustava 4:3 s pruhy
    let outside = w.x < 0 || w.x >= den.x || w.y < 0 || w.y >= den.y;
    if (p.mode == 1u && outside) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    // bod obrazovky w * screen / viewport: cela cast presne v celych cislech (deleni ve float
    // smi byt na GPU o par bitu nepresne a u kazdeho 60. radku by misto k vyslo k - epsilon,
    // tj. o bod vedle), zaokrouhleno dolu i pro zaporne x; desetinna cast zvlast pro scroll
    let num = w * vec2<i32>(p.screen);
    var si = num / den;
    var rem = num - si * den;
    if (rem.x < 0) {
        si.x -= 1;
        rem.x += den.x;
    }
    if (rem.y < 0) {
        si.y -= 1;
        rem.y += den.y;
    }
    if (p.mode == 1u) {
        return out(with_cursor(ints(textureLoad(overlay, si, 0)), si));
    }
    // pozadi; pri strankovem prolinani obe pozadi (posunuta do stran, rozmazana) prolnuta
    var c: vec3<i32>;
    if (p.sweep.w != 0) {
        let a = bg_color(point(si, rem, den, p.bg_scroll), false, p.sweep.y);
        let b = bg_color(point(si, rem, den, p.other_bg_scroll), true, p.sweep.y);
        c = (a * (256 - p.sweep.x) + b * p.sweep.x) / 256;
    } else {
        c = bg_texel(point(si, rem, den, p.bg_scroll), false);
    }
    // obsah stranky nad pozadim (s pruhlednosti pri prolinani)
    let pi = point(si, rem, den, p.scroll);
    if (pi.x >= 0 && pi.y >= 0 && u32(pi.x) < p.page_size.x && u32(pi.y) < p.page_size.y) {
        let pc = textureLoad(page, pi, 0);
        if (pc.a > 0.0) {
            c = (ints(pc) * p.content_alpha + c * (256 - p.content_alpha)) / 256;
        }
    }
    // zvetseny obrazek: uvnitr obdelniku pixel stranky (nejblizsi soused, pruhledne = cerne),
    // mimo nej zbytek ztmaveny (stejne jako `ZoomFrame::source` na CPU)
    if (p.mode == 0u && p.zoom.y != 0) {
        let wp = vec2<i32>(floor(pos.xy));
        let d = p.zoom_dst;
        if (wp.x >= d.x && wp.y >= d.y && wp.x < d.x + d.z && wp.y < d.y + d.w) {
            let sp = p.zoom_src.xy + (wp - d.xy) * p.zoom_src.zw / d.zw;
            c = vec3<i32>(0);
            if (sp.x >= 0 && sp.y >= 0 && u32(sp.x) < p.page_size.x && u32(sp.y) < p.page_size.y) {
                let zc = textureLoad(page, sp, 0);
                if (zc.a > 0.0) {
                    c = ints(zc);
                }
            }
        } else {
            c = c * p.zoom.x / 256;
        }
    }
    if (p.mode == 0u) {
        return out(dim(with_cursor(c, si)));
    }
    var top = dim(c);
    if (!outside) {
        let o = textureLoad(overlay, si, 0);
        if (o.a > 0.0) {
            top = ints(o);
        }
    }
    return out(with_cursor(top, si));
}
