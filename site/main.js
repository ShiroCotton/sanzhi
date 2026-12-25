const WORDS = {"我":{"p":"wǒ","m":"I, me"},"想":{"p":"xiǎng","m":"to want, to think, to miss"},"喝":{"p":"hē","m":"to drink"},"奶茶":{"p":"nǎichá","m":"milk tea","c":[["奶","milk, breast"],["茶","tea, tea plant"]]},"花":{"p":"huā","m":"flower, blossom, fancy pattern"},"狗":{"p":"gǒu","m":"dog"},"爱":{"p":"ài","m":"to love, to be fond of, to like"},"家":{"p":"jiā","m":"home, family"},"茶":{"p":"chá","m":"tea, tea plant"},"梦":{"p":"mèng","m":"dream, to dream"},"风":{"p":"fēng","m":"wind, news, style"},"春":{"p":"chūn","m":"spring, the season"},"好":{"p":"hǎo","m":"good, well"},"月":{"p":"yuè","m":"month, moon"},"心":{"p":"xīn","m":"heart, mind, intention"},"云":{"p":"yún","m":"cloud, to say"},"早":{"p":"zǎo","m":"early, morning"},"学":{"p":"xué","m":"to study, to learn"},"天":{"p":"tiān","m":"day, sky"},"水":{"p":"shuǐ","m":"water"},"雨":{"p":"yǔ","m":"rain"},"书":{"p":"shū","m":"book"},"笑":{"p":"xiào","m":"to laugh, to smile, to laugh at"},"牛肉":{"p":"niúròu","m":"beef","c":[["牛","ox, cow"],["肉","meat, flesh"]]},"面馆":{"p":"miànguǎn","m":"noodle restaurant","c":[["面","face, noodles"],["馆","building, shop"]]},"今日":{"p":"jīnrì","m":"today","c":[["今","now, the present time"],["日","day"]]},"推荐":{"p":"tuījiàn","m":"to recommend","c":[["推","to push, to cut"],["荐","to recommend"]]},"牛肉面":{"p":"niúròumiàn","m":"beef noodle soup","c":[["牛","ox, cow"],["肉","meat, flesh"],["面","face, noodles"]]},"小笼包":{"p":"xiǎolóngbāo","m":"steamed dumpling","c":[["小","small, little"],["笼","cage, basket"],["包","to cover, to wrap"]]},"豆浆":{"p":"dòujiāng","m":"soy milk","c":[["豆","bean"],["浆","thick liquid, to starch"]]},"明天":{"p":"míngtiān","m":"tomorrow","c":[["明","bright, clear"],["天","day"]]},"去":{"p":"qù","m":"to go"},"公园":{"p":"gōngyuán","m":"park","c":[["公","public, common"],["园","garden, park"]]},"散步":{"p":"sànbù","m":"to take a walk, to go for a walk","c":[["散","to scatter, to break up"],["步","a step, a pace"]]},"吗":{"p":"ma","m":"makes a yes or no question"},"的":{"p":"de","m":"'s, of"},"下午":{"p":"xiàwǔ","m":"afternoon, p.m.","c":[["下","down, under"],["午","noon"]]},"见":{"p":"jiàn","m":"to see, to meet, to appear"},"慢慢来":{"p":"mànmànlái","m":"take your time, take it easy","c":[["慢","slow"],["慢","slow"],["来","to come"]]},"不":{"p":"bù","m":"not, no"},"着急":{"p":"zháojí","m":"to worry, to feel anxious, to feel a sense of urgency","c":[["着","to touch, to feel"],["急","urgent, pressing"]]},"学习":{"p":"xuéxí","m":"to learn, to study","c":[["学","to study, to learn"],["习","to practice, to study"]]},"中文":{"p":"Zhōngwén","m":"Chinese language","c":[["中","middle, in"],["文","language, culture"]]},"很":{"p":"hěn","m":"very"},"有意思":{"p":"yǒuyìsi","m":"interesting, meaningful, enjoyable","c":[["有","to have"],["意","idea, thought"],["思","to think, to consider"]]},"需要":{"p":"xūyào","m":"to need, to want, to demand","c":[["需","to need"],["要","to want, to need"]]},"时间":{"p":"shíjiān","m":"time","c":[["时","time, hour, when"],["间","between, among"]]},"但是":{"p":"dànshì","m":"but, however","c":[["但","but"],["是","is, are, to be"]]},"三":{"p":"sān","m":"three"},"只":{"p":"zhī","m":"counting word for animals"},"今天":{"p":"jīntiān","m":"today, the present time, now","c":[["今","now, the present time"],["天","day"]]},"天气":{"p":"tiānqì","m":"weather","c":[["天","day"],["气","gas, air"]]},"真":{"p":"zhēn","m":"really, truly, indeed"}};

// The address for donations. While this is empty, the tile says "Opens soon". All other addresses are in index.html.
const DONATE = '';

const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => [...r.querySelectorAll(s)];
const calm = matchMedia('(prefers-reduced-motion: reduce)').matches;
const touch = matchMedia('(hover: none)').matches;
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
const mix = (a, b, t) => a + (b - a) * t;
const TAU = Math.PI * 2;
const ticks = new Set();

/* ---------- links ---------- */
const pop = $('#pop');
let popTimer;
function say(text) {
  pop.textContent = text;
  pop.classList.add('on');
  clearTimeout(popTimer);
  popTimer = setTimeout(() => pop.classList.remove('on'), 2600);
}
/* ---------- Mac or Windows ---------- */
const root = document.documentElement;
const platform = navigator.userAgentData?.platform || navigator.platform || '';
root.dataset.here = /win/i.test(platform) ? 'win' : 'mac';
function system(os) {
  root.dataset.os = os;
  $$('.pick button').forEach(b => b.setAttribute('aria-pressed', b.dataset.os === os));
}
system(root.dataset.here);
$$('.pick button').forEach(b => b.addEventListener('click', () => system(b.dataset.os)));
// "Download" in the menu gives the app for this computer. A phone or an iPad goes to the two buttons.
if (/win/i.test(platform) || /mac/i.test(platform) && navigator.maxTouchPoints < 2) $('[data-link=download]').href = $(`[data-link=${root.dataset.here}]`).href;
// After a download, the steps for that computer are what you need next.
$$('[data-link=mac],[data-link=win],[data-link=download]').forEach(a => a.addEventListener('click', () => {
  system(a.dataset.link === 'download' ? root.dataset.here : a.dataset.link);
  setTimeout(() => $('#install').scrollIntoView({ behavior: calm ? 'auto' : 'smooth' }), 350);
}));

$$('[data-link]').forEach(a => {
  const kind = a.dataset.link;
  if (kind === 'donate') {
    if (DONATE) a.href = DONATE;
    else {
      if (a.classList.contains('tile')) { a.classList.add('off'); $('.go', a).textContent = 'Opens soon'; }
      a.addEventListener('click', e => { e.preventDefault(); say('Donations open soon'); });
      return;
    }
  }
  if (!['mac', 'win', 'download'].includes(kind)) { a.target = '_blank'; a.rel = 'noopener'; }
});

/* ---------- the card ---------- */
const card = (() => {
  const el = $('#card'), body = $('.body', el), peek = $('.peek', el);
  const word = $('.top b', el), py = $('.py', el), en = $('.en', el), chars = $('.chars', el), add = $('.add', el);
  const saved = new Set();
  const heads = { shiro: 76, king: 66, cotton: 84 };
  let owner = null, rect = null, open = false, x = 0, y = 0, timer, up = true, inside = false;

  const above = r => r.top - body.offsetHeight - 64 > 70 || r.top > innerHeight - r.bottom;
  /** Where the card goes for a word at `r`, over it or under it. */
  function spot(r, over) {
    const w = el.offsetWidth, h = body.offsetHeight, side = 12;
    return [clamp((r.left + r.right) / 2 - w / 2, side, innerWidth - w - side), over ? Math.max(58, r.top - h - 14) : Math.min(r.bottom + 60, innerHeight - h - side)];
  }
  function fill(w) {
    const d = WORDS[w];
    word.textContent = w; py.textContent = d.p; en.textContent = d.m;
    chars.innerHTML = (d.c || []).map(([c, m]) => `<div><b>${c}</b>${m}</div>`).join('');
  }
  /** Would the card for the word `w` at `r` leave all these boxes free, also with Shiro's head on it? Only while the card is closed. */
  function fits(w, r, boxes) {
    fill(w);
    const [x, y] = spot(r, above(r)), right = x + el.offsetWidth, gap = 6;
    const free = (left, top, right, bottom) => boxes.every(b => left > b.right || right < b.left || top > b.bottom || bottom < b.top);
    return free(x, y - gap, right, y + body.offsetHeight + gap) && free(right - 52 - heads.shiro, y - 54, right - 52, y);
  }
  function place(first) {
    const r = rect(), w = el.offsetWidth, cx = (r.left + r.right) / 2;
    if (first) up = above(r);
    const [tx, ty] = spot(r, up);
    el.style.setProperty('--ox', clamp(cx - tx, 24, w - 24) + 'px');
    el.style.setProperty('--oy', up ? '100%' : '-30px');
    if (first) { x = tx; y = ty; } else { x = mix(x, tx, .2); y = mix(y, ty, .2); }
    el.style.transform = `translate3d(${x}px,${y}px,0)`;
    if (r.bottom < -40 || r.top > innerHeight + 40) hide(true);
  }
  function show(id, w, getRect, dog = 'shiro') {
    clearTimeout(timer);
    if (owner === id && open) return;
    if (!WORDS[w]) return;
    owner = id; rect = getRect;
    fill(w);
    add.classList.toggle('done', saved.has(w));
    peek.src = PICS['head-' + dog];
    const high = Math.round(heads[dog] * .69);
    peek.style.width = heads[dog] + 'px'; peek.style.height = high + 'px'; peek.style.top = -high + 'px';
    if (open) { el.classList.remove('on'); el.style.transition = 'none'; void el.offsetWidth; el.style.transition = ''; }
    open = true;
    place(true);
    el.classList.add('on');
  }
  function hide(now) {
    clearTimeout(timer);
    timer = setTimeout(() => {
      if (inside && !now) return;
      open = false; owner = null;
      el.classList.remove('on');
    }, now ? 0 : 170);
  }
  el.addEventListener('pointerenter', e => { if (e.pointerType === 'mouse') { inside = true; clearTimeout(timer); } });
  el.addEventListener('pointerleave', e => { if (e.pointerType === 'mouse') { inside = false; hide(); } });
  add.addEventListener('click', () => {
    const w = word.textContent;
    saved.has(w) ? saved.delete(w) : saved.add(w);
    add.classList.toggle('done', saved.has(w));
  });
  $('.snd', el).addEventListener('click', () => speak(word.textContent));
  ticks.add(() => { if (open) place(false); });
  return { show, hide, fits, get owner() { return owner; }, get open() { return open; }, el };
})();

function speak(text) {
  if (!('speechSynthesis' in window)) return;
  speechSynthesis.cancel();
  const u = new SpeechSynthesisUtterance(text);
  u.lang = 'zh-CN'; u.rate = .85;
  speechSynthesis.speak(u);
}

/* words in the page */
let lit = null;
function light(w) { if (lit === w) return; lit?.classList.remove('lit'); lit = w; w?.classList.add('lit'); }
function openWord(w, dog) { light(w); card.show(w, w.dataset.w, () => w.getBoundingClientRect(), dog); }
function closeWord() { light(null); card.hide(); }
$$('.w').forEach(w => {
  w.addEventListener('pointerenter', e => { if (e.pointerType === 'mouse') openWord(w); });
  w.addEventListener('pointerleave', e => { if (e.pointerType === 'mouse') closeWord(); });
  w.addEventListener('click', () => { ghost.rest(); openWord(w); });
});
addEventListener('pointerdown', e => {
  if (e.pointerType !== 'mouse' && !e.target.closest('.w,.card,.hero,.foot')) { light(null); card.hide(true); }
});

/* ---------- pictures ---------- */
const PICS = {};
['white', 'cream', 'blue', 'gold', 'plum', 'poppy', 'lotus', 'anemone', 'peony', 'cosmos',
  'white-far', 'cream-far', 'blue-far', 'gold-far', 'plum-far', 'poppy-far', 'anemone-far', 'peony-far', 'shiro', 'king', 'cotton', 'head-shiro', 'head-king', 'head-cotton']
  .forEach(n => { PICS[n] = `assets/${n}.webp`; });
const loaded = {}, nothing = document.createElement('canvas');
function picture(n) {
  return loaded[n] ||= new Promise(ok => {
    const i = new Image();
    i.onload = () => (i.decode ? i.decode() : Promise.resolve()).then(() => ok(i), () => ok(i));
    i.onerror = () => ok(nothing);   // one lost flower must not stop the page
    i.src = PICS[n];
  });
}

/* ---------- the meadow: flowers on springs, falling petals, three dogs ---------- */
// Where the round middle of each flower is, and how big the character on it can be.
const HEART = {
  white: [.494, .496, .205], cream: [.496, .489, .205], blue: [.496, .481, .205], gold: [.486, .493, .205],
  plum: [.495, .51, .146], poppy: [.495, .489, .178], lotus: [.497, .507, .172], anemone: [.49, .493, .175], peony: [.48, .483, .156], cosmos: [.492, .503, .182],
};
// One petal, cut from the picture: x, y, width, height. Then its size when it falls.
const FALL = {
  daisy: [239, 6, 82, 170, 26, 54],
  plum: [160, 8, 230, 200, 40, 36], poppy: [170, 20, 210, 170, 42, 36], lotus: [205, 10, 140, 160, 30, 40], anemone: [172, 12, 200, 180, 40, 40], peony: [180, 12, 200, 110, 40, 28], cosmos: [196, 12, 168, 200, 34, 44],
};

class Meadow {
  constructor(canvas, layouts) {
    this.c = canvas; this.g = canvas.getContext('2d'); this.layouts = layouts;
    this.box = canvas.parentElement;
    this.petals = []; this.t = Math.random() * 50; this.look = { x: 0, y: 0, tx: 0, ty: 0 };
    this.ptr = { x: -9999, y: -9999, vx: 0, vy: 0 };
    this.seen = true; this.grab = null; this.over = null; this.ready = false; this.scroll = 0;
    new IntersectionObserver(([e]) => { this.seen = e.isIntersecting; }, { rootMargin: '60px' }).observe(canvas);
    Promise.all(Object.keys(PICS).filter(n => !n.startsWith('head')).map(async n => [n, await picture(n)]))
      .then(all => { this.pic = Object.fromEntries(all); this.build(); this.ready = true; });
    let w = 0, h = 0, wait;
    new ResizeObserver(() => {
      if (!this.pic || (canvas.clientWidth === w && Math.abs(canvas.clientHeight - h) < 90)) return;
      clearTimeout(wait);
      wait = setTimeout(() => { w = canvas.clientWidth; h = canvas.clientHeight; this.build(); }, 120);
    }).observe(canvas);
    this.listen();
    ticks.add((dt) => { if (this.ready && this.seen) { this.step(dt); this.draw(); } });
  }

  build() {
    const W = this.W = this.c.clientWidth, H = this.H = this.c.clientHeight;
    const d = this.d = Math.min(devicePixelRatio || 1, 2);
    this.c.width = W * d; this.c.height = H * d;
    const tall = W < 760 || (W < 1100 && H > W);
    const L = tall ? this.layouts.phone : this.layouts.desk;
    const u = this.u = tall ? clamp(Math.min(W / 390, H / 800), .8, 1.6) : clamp(Math.min(H / 900, W / 1300), .66, 1.35);
    // On a low window the dogs get smaller and sit lower, so the buttons never cover a face.
    let small = u, lower = 0;
    const row = !tall && this.box.querySelector('.row');
    if (row) {
      let under = row.offsetHeight + 18;
      for (let e = row; e && e !== this.box; e = e.offsetParent) under += e.offsetTop;
      const big = L.filter(o => o.dog).reduce((a, b) => a.s > b.s ? a : b), h = big.s * .93, y = big.y * H;
      small = clamp((y - under) / h, .66, u);
      lower = Math.max(0, under - y + h * small);
    }
    const old = this.items;
    this.items = L.map((o, i) => {
      const s = o.s * (o.dog ? small : u), it = {
        ...o, s, rx: o.x * W, ry: o.y * H + (o.dog ? lower : 0), dx: old ? 0 : (Math.random() - .5) * 60, dy: old ? 0 : 140 + Math.random() * 160,
        vx: 0, vy: 0, r: 0, vr: 0, a: i * 1.73, pop: 1, vp: 0, hop: 0, vh: 0, lean: 0,
      };
      if (o.t) {
        it.bx = it.rx + (o.lean || 0) * W + (it.rx < W / 2 ? -1 : 1) * s * .12;
        it.len = Math.max(60, H + 30 - it.ry);
        it.img = o.far ? this.pic[o.t + '-far'] : this.head(o.t, o.c, s);
      } else it.img = this.scaled(this.pic[o.dog], s);
      return it;
    });
    // The free sky ends where the highest dog begins. The text on phones and tablets is centred in it.
    const top = Math.min(...this.items.filter(i => i.dog).map(i => i.ry - i.s * .93));
    this.box.style.setProperty('--floor', Math.round(H - top) + 'px');
    this.leaf = this.makeLeaf();
    this.petal = {};
    for (const t of new Set(this.items.map(i => i.t).filter(Boolean))) this.petal[t] = this.makePetal(t);
  }

  sheet(w, h) { const c = document.createElement('canvas'); c.width = Math.ceil(w); c.height = Math.ceil(h); return c; }
  scaled(img, s) {
    const c = this.sheet(s * this.d, s * this.d), g = c.getContext('2d');
    g.imageSmoothingQuality = 'high'; g.drawImage(img, 0, 0, c.width, c.height);
    return c;
  }
  head(type, char, s) {
    const c = this.scaled(this.pic[type], s), g = c.getContext('2d'), n = c.width, [hx, hy, size] = HEART[type];
    if (char) {
      g.font = `600 ${n * size}px "PingFang SC","Hiragino Sans GB","Noto Sans SC","Microsoft YaHei",sans-serif`;
      g.textAlign = 'center'; g.textBaseline = 'middle'; g.fillStyle = '#0A0A0A';
      const m = g.measureText(char);
      const dy = (m.actualBoundingBoxAscent - m.actualBoundingBoxDescent) / 2;
      const dx = (m.actualBoundingBoxLeft - m.actualBoundingBoxRight) / 2;
      g.fillText(char, n * hx + dx, n * hy + dy);
    }
    return c;
  }
  makePetal(type) {
    const [x, y, pw, ph, fw, fh] = FALL[type] || FALL.daisy, k = this.d * this.u * 1.15, w = fw * k, h = fh * k, c = this.sheet(w, h), g = c.getContext('2d');
    c.fall = [fw, fh];
    g.beginPath(); g.ellipse(w / 2, h / 2, w * .44, h * .48, 0, 0, TAU); g.clip();
    g.drawImage(this.pic[type], x, y, pw, ph, 0, 0, w, h);
    return c;
  }
  makeLeaf() {
    const c = this.sheet(260, 90), g = c.getContext('2d'), f = g.createLinearGradient(0, 0, 0, 90);
    f.addColorStop(0, '#8CC152'); f.addColorStop(.5, '#6BA53A'); f.addColorStop(1, '#4C8527');
    g.beginPath(); g.moveTo(2, 50); g.bezierCurveTo(60, -6, 170, -4, 256, 34); g.bezierCurveTo(180, 92, 70, 96, 2, 50);
    g.fillStyle = f; g.fill();
    g.beginPath(); g.moveTo(4, 50); g.quadraticCurveTo(120, 34, 246, 35); g.strokeStyle = 'rgba(225,245,190,.75)'; g.lineWidth = 2.4; g.stroke();
    return c;
  }

  at(it) { const p = this.depth(it); return { x: it.rx + it.dx + p.x, y: it.ry + it.dy + p.y }; }
  depth(it) {
    const z = it.far ? (it.z || 1.6) : it.back ? .35 : it.dog ? .55 : .8;
    return { x: -this.look.x * 16 * z, y: -this.look.y * 9 * z - this.scroll * (it.far ? 150 : it.dog ? 60 : 90 + it.len * .1) };
  }
  hit(x, y) {
    for (let i = this.items.length - 1; i >= 0; i--) {
      const it = this.items[i];
      if (it.far || it.back) continue;
      const p = this.at(it);
      if (it.t) { if (Math.hypot(x - p.x, y - p.y) < it.s * .47) return it; }
      else if (Math.abs(x - p.x) < it.s * .27 && y > p.y - it.s * .92 && y < p.y) return it;
    }
    return null;
  }
  rect(it) {
    const b = this.c.getBoundingClientRect(), p = this.at(it), r = it.t ? it.s * .3 : 0;
    if (it.t) return { left: b.left + p.x - r, right: b.left + p.x + r, top: b.top + p.y - r, bottom: b.top + p.y + r };
    return { left: b.left + p.x - 40, right: b.left + p.x + 40, top: b.top + p.y - it.s * .93 + it.hop, bottom: b.top + p.y - it.s * .5 };
  }
  /** The head and the chest of a dog. */
  front(it) { const b = this.c.getBoundingClientRect(), p = this.at(it), x = b.left + p.x, y = b.top + p.y, s = it.s; return { left: x - s * .28, right: x + s * .28, top: y - s * .93, bottom: y - s * .3 }; }
  shed(it, n) {
    const p = this.at(it);
    for (let i = 0; i < n && this.petals.length < 70; i++) {
      const a = Math.random() * TAU, r = it.s * .34;
      this.petals.push({
        t: it.t, x: p.x + Math.cos(a) * r, y: p.y + Math.sin(a) * r, vx: Math.cos(a) * 40 + it.vx * .12, vy: Math.sin(a) * 26 + it.vy * .1 - 20,
        r: a + Math.PI / 2, vr: (Math.random() - .5) * 3, f: Math.random() * TAU, vf: 2 + Math.random() * 3, k: .7 + Math.random() * .5, life: 0,
      });
    }
  }
  enter(it) {
    this.over = it;
    this.box.style.cursor = it ? (it.t ? 'grab' : 'pointer') : '';
    if (!it) { card.hide(); return; }
    if (it.t) { it.vp += 2.2; if (Math.random() < .5) this.shed(it, 1); card.show(it, it.c, () => this.rect(it)); }
    else { if (it.hop > -4) it.vh = -340 * this.u; card.show(it, '狗', () => this.rect(it), it.dog); }
    $('#hint')?.classList.add('gone');
  }

  listen() {
    const box = this.box, pt = e => { const b = this.c.getBoundingClientRect(); return [e.clientX - b.left, e.clientY - b.top]; };
    box.addEventListener('pointermove', e => {
      if (!this.ready) return;
      ghost.quiet = true;
      const [x, y] = pt(e), p = this.ptr;
      p.vx = x - p.x; p.vy = y - p.y; p.x = x; p.y = y;
      this.look.tx = x / this.W * 2 - 1; this.look.ty = y / this.H * 2 - 1;
      if (this.grab || e.pointerType !== 'mouse') return;
      const blocked = e.target.closest('a,button');
      const it = blocked ? null : this.hit(x, y);
      if (it !== this.over) this.enter(it);
    });
    box.addEventListener('pointerleave', e => {
      if (e.pointerType !== 'mouse') { this.ptr.x = this.ptr.y = -9999; this.look.tx = this.look.ty = 0; return; }
      this.ptr.x = this.ptr.y = -9999; this.look.tx = this.look.ty = 0;
      if (!this.grab && this.over) { this.over = null; card.hide(); }
    });
    box.addEventListener('pointerdown', e => {
      if (!this.ready || e.target.closest('a,button')) return;
      const [x, y] = pt(e), it = this.hit(x, y);
      this.ptr.x = x; this.ptr.y = y;
      if (!it) { if (e.pointerType !== 'mouse') this.enter(null); return; }
      if (e.pointerType !== 'mouse') { this.over = null; this.enter(it); }
      if (!it.t) { it.vh = -420 * this.u; return; }
      const p = this.at(it);
      this.grab = { it, ox: p.x - x, oy: p.y - y, id: e.pointerId };
      this.shed(it, 2);
      box.style.cursor = 'grabbing';
      try { box.setPointerCapture(e.pointerId); } catch {}
    });
    const drop = e => {
      if (!this.grab || this.grab.id !== e.pointerId) return;
      const it = this.grab.it; this.grab = null;
      box.style.cursor = 'grab';
      if (Math.hypot(it.dx, it.dy) > 60) this.shed(it, 4);
    };
    box.addEventListener('pointerup', drop);
    box.addEventListener('pointercancel', drop);
    box.addEventListener('touchmove', e => { if (this.grab) e.preventDefault(); }, { passive: false });
  }

  step(dt) {
    this.t += dt;
    const t = this.t, l = this.look, q = calm ? .15 : 1;
    l.x = mix(l.x, l.tx, 1 - Math.exp(-dt * 3)); l.y = mix(l.y, l.ty, 1 - Math.exp(-dt * 3));
    const n = 2, h = dt / n;
    for (const it of this.items) {
      if (it.dog) {
        for (let i = 0; i < n; i++) { it.vh += 1500 * this.u * h; it.hop += it.vh * h; if (it.hop > 0) { it.hop = 0; it.vh = it.vh > 90 ? -it.vh * .28 : 0; } }
        const want = this.ptr.x > -999 ? clamp((this.ptr.x - it.rx) / this.W, -.5, .5) * .1 : Math.sin(t * .7 + it.a) * .012;
        it.r = mix(it.r, want, 1 - Math.exp(-dt * 5));
        it.dy = mix(it.dy, 0, 1 - Math.exp(-dt * 5)); it.dx = mix(it.dx, 0, 1 - Math.exp(-dt * 5));
        continue;
      }
      const gust = Math.sin(t * .42 - it.x * 3.2) * .6 + .4, tall = clamp(it.len / 500, .25, 1.2);
      const wx = (Math.sin(t * 1.15 + it.a) * 9 + Math.sin(t * .63 + it.a * 2.1) * 13 * gust) * tall * q;
      const wy = Math.sin(t * .9 + it.a * 1.4) * 3.5 * tall * q;
      let k = 46, c = 4.2, tx = wx, ty = wy;
      const held = this.grab && this.grab.it === it;
      if (held) {
        const o = this.depth(it);
        tx = this.ptr.x + this.grab.ox - it.rx - o.x; ty = this.ptr.y + this.grab.oy - it.ry - o.y;
        const far = Math.hypot(tx, ty), max = Math.min(320 * this.u, it.len * .9);
        if (far > max) { const m = max + (far - max) * .18; tx *= m / far; ty *= m / far; }
        k = 260; c = 24;
        if (Math.hypot(it.vx, it.vy) > 900 && Math.random() < dt * 9) this.shed(it, 1);
      } else if (this.ptr.x > -999 && !it.far && this.over !== it) {
        const px = it.rx + it.dx - this.ptr.x, py = it.ry + it.dy - this.ptr.y, r = Math.hypot(px, py), R = it.s * 1.15;
        if (r < R && r > 1) { const f = (1 - r / R) * 26; tx += px / r * f; ty += py / r * f; }
      }
      if (this.over === it && !held) { tx *= .25; ty *= .25; c = 8; }
      for (let i = 0; i < n; i++) {
        it.vx += ((tx - it.dx) * k - it.vx * c) * h; it.vy += ((ty - it.dy) * k - it.vy * c) * h;
        it.dx += it.vx * h; it.dy += it.vy * h;
        const rt = clamp(it.dx / it.len * 1.1, -.9, .9) + clamp(it.vx * .00016, -.2, .2);
        it.vr += ((rt - it.r) * 60 - it.vr * 7) * h; it.r += it.vr * h;
        const pt = this.over === it ? 1.06 : 1;
        it.vp += ((pt - it.pop) * 240 - it.vp * 14) * h; it.pop += it.vp * h;
      }
    }
    if (!calm && Math.random() < dt * .22) { const f = this.items.filter(i => i.t && !i.far && !i.back); if (f.length) this.shed(f[Math.random() * f.length | 0], 1); }
    this.petals = this.petals.filter(p => {
      p.life += dt; p.f += p.vf * dt;
      p.vx += (Math.sin(p.f) * 46 + 14 - p.vx * 1.5) * dt; p.vy += (115 - p.vy * 1.55) * dt;
      p.x += p.vx * dt; p.y += p.vy * dt; p.r += (p.vr + Math.sin(p.f) * .8) * dt;
      return p.y < this.H + 60 && p.life < 14;
    });
  }

  stem(it, p) {
    const g = this.g, H = this.H, o = this.depth(it), bx = it.bx + o.x, by = H + 30;
    const cx = bx + (it.rx + o.x - bx) * .25, cy = by - (by - it.ry - o.y) * .58;
    const w = clamp(it.s * .052, 3, 13);
    const line = (off, lw, col) => {
      g.beginPath(); g.moveTo(bx + off, by); g.quadraticCurveTo(cx + off, cy, p.x + off * .5, p.y);
      g.lineWidth = lw; g.strokeStyle = col; g.stroke();
    };
    g.lineCap = 'round';
    line(0, w, '#4E8A2C'); line(-w * .12, w * .66, '#72AE40'); line(-w * .22, w * .2, 'rgba(214,240,170,.75)');
    if (it.len < 150 || it.back) return;
    const on = (u, side, size) => {
      const a = (1 - u) ** 2, b = 2 * u * (1 - u), c = u * u;
      const x = a * bx + b * cx + c * p.x, y = a * by + b * cy + c * p.y;
      const sway = Math.sin(this.t * 1.1 + it.a + u * 5) * .07 * (calm ? .2 : 1);
      g.save(); g.translate(x, y); g.scale(side, 1); g.rotate(-.62 + sway + it.r * side * .5);
      const L = it.s * size; g.drawImage(this.leaf, 0, -L * .19, L, L * .346); g.restore();
    };
    on(.3, it.a % 2 > 1 ? 1 : -1, .82); on(.52, it.a % 2 > 1 ? -1 : 1, .62);
  }

  draw() {
    const g = this.g, d = this.d;
    g.setTransform(d, 0, 0, d, 0, 0); g.clearRect(0, 0, this.W, this.H);
    for (const it of this.items) {
      const p = this.at(it);
      if (it.dog) {
        const s = it.s, b = 1 + Math.sin(this.t * 1.9 + it.a) * .006 - clamp(it.vh, -400, 400) * .00006;
        g.save(); g.translate(p.x, p.y + it.hop); g.rotate(it.r); g.scale(2 - b, b);
        g.drawImage(it.img, -s / 2, -s, s, s); g.restore();
        continue;
      }
      if (!it.far) this.stem(it, p);
      const s = it.s * it.pop;
      if (it.far) { g.drawImage(it.img, p.x - s / 2, p.y - s / 2, s, s); continue; }
      g.save(); g.translate(p.x, p.y); g.rotate(it.r); g.drawImage(it.img, -s / 2, -s / 2, s, s); g.restore();
    }
    for (const p of this.petals) {
      const img = this.petal[p.t], w = img.fall[0] * this.u * p.k, h = img.fall[1] * this.u * p.k;
      g.save(); g.globalAlpha = clamp(p.life * 6, 0, 1); g.translate(p.x, p.y); g.rotate(p.r); g.scale(.3 + .7 * Math.abs(Math.cos(p.f)), 1);
      g.drawImage(img, -w / 2, -h / 2, w, h); g.restore();
    }
  }
}

const hero = new Meadow($('#field'), {
  desk: [
    { x: .30, y: .74, s: 78, t: 'plum', back: 1 }, { x: .355, y: .70, s: 60, t: 'white', back: 1 }, { x: .655, y: .71, s: 68, t: 'anemone', back: 1 }, { x: .71, y: .77, s: 74, t: 'cosmos', back: 1 },
    { x: .064, y: .385, s: 206, t: 'peony', c: '花' }, { x: .938, y: .365, s: 192, t: 'poppy', c: '爱' },
    { x: .015, y: .64, s: 150, t: 'blue', c: '云' }, { x: .978, y: .605, s: 156, t: 'gold', c: '好' },
    { x: .175, y: .60, s: 196, t: 'plum', c: '春' }, { x: .835, y: .575, s: 186, t: 'white', c: '家' },
    { x: .285, y: .83, s: 150, t: 'anemone', c: '梦' }, { x: .725, y: .85, s: 140, t: 'gold', c: '笑' },
    { dog: 'cotton', x: .425, y: .965, s: 322 }, { dog: 'king', x: .572, y: .965, s: 372 }, { dog: 'shiro', x: .497, y: .985, s: 300 },
    { x: .108, y: .81, s: 168, t: 'cream', c: '茶' }, { x: .888, y: .81, s: 168, t: 'anemone', c: '月' },
    { x: .352, y: .925, s: 132, t: 'cosmos', c: '早' }, { x: .655, y: .93, s: 142, t: 'lotus', c: '水' },
    { x: .0, y: 1.0, s: 380, t: 'poppy', far: 1, z: 2 }, { x: .215, y: 1.09, s: 300, t: 'gold', far: 1 }, { x: .80, y: 1.09, s: 320, t: 'plum', far: 1 }, { x: 1.0, y: 1.0, s: 400, t: 'blue', far: 1, z: 2 },
  ],
  phone: [
    { x: .05, y: .735, s: 116, t: 'peony', c: '花' }, { x: .95, y: .725, s: 106, t: 'poppy', c: '爱' },
    { x: .20, y: .80, s: 92, t: 'plum', c: '春' }, { x: .83, y: .805, s: 84, t: 'white', c: '家' },
    { dog: 'cotton', x: .34, y: 1.0, s: 164 }, { dog: 'king', x: .66, y: 1.0, s: 186 }, { dog: 'shiro', x: .50, y: 1.012, s: 154 },
    { x: .06, y: .89, s: 94, t: 'anemone', c: '梦' }, { x: .95, y: .89, s: 90, t: 'gold', c: '好' },
    { x: .0, y: 1.0, s: 190, t: 'blue', far: 1 }, { x: 1.0, y: 1.01, s: 200, t: 'plum', far: 1 },
  ],
});
const foot = new Meadow($('#field2'), {
  desk: [
    { x: .10, y: .34, s: 198, t: 'lotus', c: '风' }, { x: .90, y: .30, s: 204, t: 'peony', c: '书' },
    { x: .02, y: .56, s: 154, t: 'poppy', c: '学' }, { x: .98, y: .52, s: 160, t: 'cosmos', c: '心' },
    { x: .20, y: .60, s: 168, t: 'blue', c: '天' }, { x: .80, y: .56, s: 174, t: 'anemone', c: '雨' },
    { dog: 'king', x: .38, y: .93, s: 320 }, { dog: 'cotton', x: .62, y: .93, s: 290 }, { dog: 'shiro', x: .50, y: .94, s: 262 },
    { x: .29, y: .76, s: 130, t: 'gold', c: '好' }, { x: .71, y: .75, s: 148, t: 'plum', c: '花' },
    { x: .06, y: .93, s: 320, t: 'peony', far: 1 }, { x: .94, y: .94, s: 330, t: 'white', far: 1 },
  ],
  phone: [
    { x: .04, y: .50, s: 100, t: 'lotus', c: '风' }, { x: .96, y: .47, s: 104, t: 'peony', c: '书' },
    { x: .18, y: .62, s: 88, t: 'blue', c: '天' }, { x: .84, y: .60, s: 88, t: 'cosmos', c: '心' },
    { dog: 'king', x: .30, y: .84, s: 176 }, { dog: 'cotton', x: .70, y: .84, s: 162 }, { dog: 'shiro', x: .50, y: .85, s: 150 },
  ],
});

/* ---------- menu ---------- */
(() => {
  const nav = $('#nav'), drop = $('#drop'), buttons = $$('.menu button'), panels = $$('.panel'), glide = $('.glide'), burger = $('.burger');
  const phone = matchMedia('(max-width:1040px),(hover:none) and (max-width:1400px)');
  let now = -1, timer;
  function open(i) {
    clearTimeout(timer);
    if (i === now) return;
    const first = now < 0, b = buttons[i], n = nav.getBoundingClientRect(), r = b.getBoundingClientRect();
    drop.style.setProperty('--dir', i > now ? 1 : -1);
    drop.classList.toggle('first', first);
    drop.style.setProperty('--x', (r.left + r.width / 2 - n.left - 165) + 'px');
    if (first) void drop.offsetWidth;
    drop.classList.remove('first');
    panels.forEach((p, k) => { p.classList.toggle('on', k === i); p.classList.toggle('left', k === now); });
    buttons.forEach((x, k) => x.setAttribute('aria-expanded', k === i));
    drop.style.height = panels[i].offsetHeight + 'px';
    drop.classList.add('on'); glide.style.opacity = 0;
    now = i;
  }
  function close() {
    now = -1; drop.classList.remove('on');
    buttons.forEach(x => x.setAttribute('aria-expanded', false));
    burger.setAttribute('aria-expanded', false);
  }
  const later = () => { if (phone.matches) return; clearTimeout(timer); timer = setTimeout(close, 220); };
  buttons.forEach((b, i) => {
    b.addEventListener('pointerenter', e => { if (e.pointerType === 'mouse') open(i); });
    b.addEventListener('click', () => open(i));
  });
  nav.addEventListener('pointerleave', later);
  drop.addEventListener('pointerenter', () => clearTimeout(timer));
  $$('.panel a').forEach(a => {
    a.addEventListener('pointerenter', () => { glide.style.transform = `translateY(${a.offsetTop}px)`; glide.style.height = a.offsetHeight + 'px'; glide.style.opacity = 1; });
    a.addEventListener('click', close);
  });
  burger.addEventListener('click', () => {
    const on = !drop.classList.contains('on');
    if (!on) return close();
    drop.style.height = ''; drop.classList.add('on'); burger.setAttribute('aria-expanded', true);
  });
  addEventListener('keydown', e => { if (e.key === 'Escape') { close(); card.hide(true); } });
  addEventListener('scroll', () => { if (now >= 0) later(); }, { passive: true });
  phone.addEventListener('change', close);
  document.addEventListener('pointerdown', e => { if (!nav.contains(e.target)) close(); });
})();

/* ---------- demo with a cursor that plays by itself ---------- */
const ghost = (() => {
  const stage = $('#stage'), el = $('#ghost'), tabs = $$('.tabs button'), pill = $('.tabs .pill'), scenes = $$('.scene');
  const order = {
    photo: ['牛肉', '面馆', '牛肉面', '小笼包'], chat: ['天气', '公园', '散步', '奶茶'], video: ['慢慢来', '着急'], page: ['学习', '时间', '有意思'],
  };
  let scene = 'photo', step = 0, phase = 'wait', clock = 0, from = [0, 0], to = [0, 0], pos = [0, 0], target = null, user = false, seen = false, hand = 0;
  const api = { quiet: false, rest() { user = true; hand = 0; el.style.opacity = 0; } };

  function movePill() { const b = tabs.find(t => t.getAttribute('aria-selected') === 'true'); pill.style.width = b.offsetWidth + 'px'; pill.style.transform = `translateX(${b.offsetLeft}px)`; }
  function go(name, byUser) {
    if (byUser) hand = 0;
    scene = name; step = 0; phase = 'wait'; clock = 0; target = null;
    tabs.forEach(t => t.setAttribute('aria-selected', t.dataset.scene === name));
    scenes.forEach(s => s.classList.toggle('on', s.dataset.name === name));
    if (card.owner?.closest?.('#stage')) closeWord();
    movePill();
  }
  tabs.forEach((t, i) => {
    t.addEventListener('click', () => go(t.dataset.scene, true));
    t.addEventListener('keydown', e => {
      const k = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
      if (k) { const n = tabs[(i + k + tabs.length) % tabs.length]; n.focus(); go(n.dataset.scene, true); }
    });
  });
  stage.addEventListener('pointerenter', e => { if (e.pointerType === 'mouse') { user = true; el.style.opacity = 0; if (target) closeWord(); target = null; } });
  stage.addEventListener('pointerleave', e => { if (e.pointerType === 'mouse') { user = false; phase = 'wait'; clock = -1; } });
  new IntersectionObserver(([e]) => {
    seen = e.isIntersecting;
    if (!seen) { el.style.opacity = 0; phase = 'wait'; clock = 0; if (target) { closeWord(); target = null; } }
  }, { threshold: .55 }).observe(stage);
  new ResizeObserver(movePill).observe(tabs[0].parentElement);

  const visible = w => { const r = w.getBoundingClientRect(), s = stage.getBoundingClientRect(); return r.left > s.left && r.right < s.right; };
  const spot = w => { const r = w.getBoundingClientRect(), s = stage.getBoundingClientRect(), k = s.width / stage.offsetWidth; return [(r.left - s.left + r.width * .62) / k, (r.top - s.top + r.height * .66) / k]; };

  ticks.add(dt => {
    if (user && touch) { hand += dt; if (hand > 7) { user = false; phase = 'wait'; clock = 0; closeWord(); } return; }
    if (!seen || user || calm || document.hidden) return;
    clock += dt;
    if (phase === 'wait' && clock > .7) {
      const words = order[scene];
      if (step >= words.length) {
        const names = tabs.map(t => t.dataset.scene);
        go(names[(names.indexOf(scene) + 1) % names.length]); return;
      }
      const all = $$(`.scene[data-name=${scene}] .w`).filter(w => w.dataset.w === words[step] && visible(w));
      step++;
      if (!all.length) return;
      target = all[all.length - 1]; from = pos[0] ? [...pos] : [stage.offsetWidth * .5, stage.offsetHeight * .8]; to = spot(target);
      phase = 'move'; clock = 0; el.style.opacity = 1;
    } else if (phase === 'move') {
      const D = 1.05, u = clamp(clock / D, 0, 1), e = u < .5 ? 4 * u * u * u : 1 - (-2 * u + 2) ** 3 / 2;
      const lift = Math.sin(u * Math.PI) * Math.hypot(to[0] - from[0], to[1] - from[1]) * .1;
      pos = [mix(from[0], to[0], e), mix(from[1], to[1], e) - lift];
      if (u >= 1) { phase = 'read'; clock = 0; openWord(target); }
    } else if (phase === 'read' && clock > 2.3) {
      closeWord(); phase = 'wait'; clock = .45;
    }
    el.style.transform = `translate3d(${pos[0]}px,${pos[1]}px,0)`;
  });
  setTimeout(movePill, 60);
  return Object.assign(api, { go });
})();

/* ---------- steps ---------- */
(() => {
  const key = $('#key'), toast = $('#toastdemo'), label = $('b', toast);
  let on = false, last = 2.2, seen = false;
  const press = () => { key.classList.add('down'); last = 0; };
  const lift = () => {
    if (!key.classList.contains('down')) return;
    key.classList.remove('down'); on = !on; label.textContent = on ? 'Hover on' : 'Hover off'; toast.classList.add('on');
  };
  key.addEventListener('pointerdown', press);
  // Enter and Space send a click without a pointer.
  key.addEventListener('click', e => { if (!e.detail) { press(); setTimeout(lift, 190); } });
  addEventListener('pointerup', lift);
  addEventListener('keydown', e => { if (e.code === 'ControlLeft' && !e.repeat) press(); if (e.key === 'Alt') hold(true); });
  addEventListener('keyup', e => { if (e.code === 'ControlLeft') lift(); if (e.key === 'Alt') hold(false); });
  new IntersectionObserver(([e]) => { seen = e.isIntersecting; }, { threshold: .4 }).observe(key);
  ticks.add(dt => {
    if (!seen || calm) return;
    last += dt;
    if (last > 3.2) { press(); setTimeout(lift, 190); }
  });

  const mini = $('#mini'), opt = $('#opt');
  let own = false, clock = 0, vis = false;
  function hold(v) { mini.classList.toggle('held', v); opt.classList.toggle('on', v); own = true; clock = 0; }
  opt.addEventListener('pointerdown', e => { e.preventDefault(); hold(true); });
  opt.addEventListener('click', e => { if (!e.detail) hold(!mini.classList.contains('held')); });
  opt.addEventListener('contextmenu', e => e.preventDefault());
  ['pointerup', 'pointercancel'].forEach(n => addEventListener(n, () => { if (own) hold(false); }));
  new IntersectionObserver(([e]) => { vis = e.isIntersecting; }, { threshold: .5 }).observe(mini);
  ticks.add(dt => {
    if (!vis || calm) return;
    clock += dt;
    if (own) { if (clock > 6) own = false; return; }
    const v = clock % 5.2 > 2.2;
    if (mini.classList.contains('held') !== v) { mini.classList.toggle('held', v); opt.classList.toggle('on', v); }
  });

  const deck = [['朋友', 'péngyou', 'friend'], ['快乐', 'kuàilè', 'happy, joyful'], ['春天', 'chūntiān', 'spring'], ['喜欢', 'xǐhuan', 'to like, to be fond of']];
  const quiz = $('#quiz'), ok = $('.ok', quiz);
  let i = 0;
  function next(step) {
    quiz.classList.add('swap');
    setTimeout(() => {
      i = (i + step) % deck.length;
      const [w, p, m] = deck[i];
      $('.q', quiz).textContent = w; $('.py', quiz).textContent = p; $('.en', quiz).textContent = m;
      $('small', quiz).textContent = `${i + 1} of ${deck.length}`; $('.prog i', quiz).style.width = (i + 1) / deck.length * 100 + '%';
      quiz.classList.remove('open', 'swap'); ok.textContent = 'Show answer';
    }, 260);
  }
  ok.addEventListener('click', () => {
    if (quiz.classList.contains('open')) return next(1);
    quiz.classList.add('open'); ok.textContent = 'Got it';
  });
  $('.again', quiz).addEventListener('click', () => next(0));
})();

/* ---------- privacy: the dot never leaves the box ---------- */
(() => {
  const flow = $('#flow'), items = $$('li', flow), track = $('.track', flow), dot = $('.track i', flow);
  let t = 0, seen = false;
  new IntersectionObserver(([e]) => { seen = e.isIntersecting; }, { threshold: .3 }).observe(flow);
  ticks.add(dt => {
    if (!seen || calm) return;
    t = (t + dt) % 5.4;
    const leg = t / 1.2, i = Math.min(3, Math.floor(leg)), f = clamp((leg - i - .45) / .55, 0, 1), e = f * f * (3 - 2 * f);
    const p = Math.min(1, (Math.min(i, 3) + (i < 3 ? e : 0)) / 3);
    const down = track.offsetHeight > track.offsetWidth;
    dot.style.transform = down ? `translateY(${p * track.offsetHeight}px)` : `translateX(${p * track.offsetWidth}px)`;
    items.forEach((li, k) => li.classList.toggle('hot', Math.abs(p * 3 - k) < .3));
  });
  $$('.code').forEach(b => b.addEventListener('click', async () => {
    try { await navigator.clipboard.writeText($('code', b).textContent); $('span', b).textContent = 'Copied'; setTimeout(() => { $('span', b).textContent = 'Copy'; }, 1800); }
    catch { say('Select the text to copy it'); }
  }));
})();

/* ---------- words fall into place ---------- */
$$('[data-words]').forEach(h => {
  const words = h.textContent.trim().split(/\s+/);
  h.setAttribute('aria-label', words.join(' '));
  h.innerHTML = words.map((w, i) => `<span class="word" aria-hidden="true" style="--i:${i}">${w}</span>`).join(' ');
});
const reveal = new IntersectionObserver(list => {
  let k = 0;
  list.forEach(e => {
    if (!e.isIntersecting) return;
    if (e.target.classList.contains('rise')) e.target.style.setProperty('--wait', k++ * 70 + 'ms');
    e.target.classList.remove('wait'); reveal.unobserve(e.target);
    $$('[data-count]', e.target).forEach(count);
  });
}, { rootMargin: '0px 0px -12% 0px' });
$$('main [data-words], main .rise').forEach(el => { if (!calm) { el.classList.add('wait'); reveal.observe(el); } });
function count(el) {
  const end = +el.dataset.count, dec = +(el.dataset.dec || 0), t0 = performance.now();
  if (end <= 1) return;
  (function run(now) {
    const u = clamp((now - t0) / 1300, 0, 1);
    el.textContent = (end * (1 - (1 - u) ** 4)).toFixed(dec);
    if (u < 1) requestAnimationFrame(run);
  })(t0);
}

/* ---------- scroll ---------- */
const stage = $('#stage'), skies = $$('.sky');
let grow = 0, heroShift = 0;
ticks.add(dt => {
  const s = scrollY, H = innerHeight;
  const want = clamp(s / H, 0, 1);
  heroShift = mix(heroShift, want, 1 - Math.exp(-dt * 12));
  hero.scroll = heroShift;
  if (hero.seen) {
    skies[0].style.transform = `translate3d(${-hero.look.x * 7}px,${-hero.look.y * 4 - heroShift * 40}px,0)`;
    const text = $('.hero-text'); text.style.transform = `translate3d(0,${-heroShift * 130}px,0)`; text.style.opacity = clamp(1.15 - heroShift * 1.7, 0, 1);
  }
  const r = stage.offsetTop + stage.offsetParent.offsetTop - s;
  grow = mix(grow, clamp((H - r) / (H * .75), 0, 1), 1 - Math.exp(-dt * 10));
  stage.style.setProperty('--in', grow.toFixed(4));
});

/* ---------- start ---------- */
let last = performance.now();
(function loop(now) {
  const dt = Math.min(.034, Math.max(.001, (now - last) / 1000)); last = now;
  ticks.forEach(f => f(dt));
  requestAnimationFrame(loop);
})(last);

const heroBits = [$('.hero h1'), ...$$('.hero .rise')];
if (!calm) heroBits.forEach(e => e.classList.add('wait'));
Promise.race([Promise.all(['peony', 'poppy', 'plum', 'anemone', 'white', 'gold', 'king', 'shiro', 'cotton'].map(picture)), new Promise(r => setTimeout(r, 2500))]).then(() => {
  requestAnimationFrame(() => requestAnimationFrame(() => {
    document.body.classList.remove('loading');
    heroBits.forEach((e, i) => { e.style.setProperty('--wait', (i ? 640 + i * 110 : 260) + 'ms'); e.classList.remove('wait'); });
    // Show the first card without a click, so nobody has to guess.
    if (!calm && !touch) setTimeout(() => {
      if (ghost.quiet || card.open || scrollY > 80 || !hero.items) return;
      // Not over the text, the buttons or a dog: on a narrow window some flowers grow right next to them.
      const taken = [...$$('.hero .btn, .hero .lead, .hero .word').map(e => e.getBoundingClientRect()), ...hero.items.filter(i => i.dog).map(i => hero.front(i))];
      const it = ['花', '春', '爱', '家', '好', '梦', '月'].map(c => hero.items.find(i => i.c === c))
        .find(i => i && hero.rect(i).top < innerHeight - 60 && card.fits(i.c, hero.rect(i), taken));
      if (!it) return;
      card.show(it, it.c, () => hero.rect(it));
      setTimeout(() => { if (!ghost.quiet && card.owner === it) card.hide(true); }, 3600);
    }, 2300);
  }));
});
