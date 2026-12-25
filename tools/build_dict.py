"""Turn data/cedict.txt.gz (CC-CEDICT, CC BY-SA 4.0) into Resources/dict.tsv."""
import gzip, os, re, collections
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SRC, OUT = ROOT + '/data/cedict.txt.gz', ROOT + '/Resources/dict.tsv'

# Most common reading of a character when it stands alone.
COMMON = dict(p.split(':') for p in '''的:de5 了:le5 着:zhe5 得:de5 地:de5 还:hai2 都:dou1 只:zhi3 行:xing2 长:chang2 好:hao3
会:hui4 为:wei4 和:he2 过:guo4 给:gei3 要:yao4 没:mei2 种:zhong3 重:zhong4 教:jiao1 看:kan4 少:shao3 大:da4 中:zhong1
发:fa1 便:bian4 乐:le4 更:geng4 空:kong1 当:dang1 倒:dao4 分:fen1 干:gan4 几:ji3 将:jiang1 角:jiao3 结:jie2 累:lei4
量:liang4 难:nan2 切:qie4 数:shu4 说:shuo1 相:xiang1 兴:xing1 应:ying1 与:yu3 正:zheng4 转:zhuan3 吗:ma5 吧:ba5
呢:ne5 啊:a5 那:na4 哪:na3 谁:shei2 上:shang4 下:xia4 子:zi3 头:tou2 里:li3 差:cha4 朝:chao2 藏:cang2 调:diao4
假:jia3 间:jian1 降:jiang4 卷:juan3 卡:ka3 落:luo4 率:lu:4 片:pian4 强:qiang2 传:chuan2 处:chu4 背:bei4 被:bei4 称:cheng1
一:yi1 不:bu4 人:ren2 家:jia1 个:ge4 又:you4 也:ye3 就:jiu4 在:zai4 有:you3 是:shi4 我:wo3 你:ni3 他:ta1 她:ta1 它:ta1
们:men5 把:ba3 从:cong2 对:dui4 到:dao4 去:qu4 来:lai2 能:neng2 可:ke3 以:yi3 想:xiang3 做:zuo4 吃:chi1 喝:he1 写:xie3
打:da3 开:kai1 关:guan1 年:nian2 月:yue4 日:ri4 时:shi2 天:tian1 很:hen3 太:tai4 最:zui4 再:zai4 才:cai2 并:bing4
折:zhe2 担:dan1 待:dai4 令:ling4 识:shi2 系:xi4 宿:su4 否:fou3 单:dan1 参:can1 曾:ceng2 石:shi2 南:nan2 万:wan4
觉:jue2 汤:tang1 车:che1 尽:jin4 似:si4 提:ti2 听:ting1 王:wang2 语:yu3 咖:ka1 挑:tiao1 弹:tan2 斗:dou4 吐:tu3 奇:qi2'''.split()
                for p in [p.replace('lu:', 'lv')])
COMMON = {k: v.replace('lv', 'lu:') for k, v in COMMON.items()}

MARK = {'a': 'āáǎà', 'e': 'ēéěè', 'i': 'īíǐì', 'o': 'ōóǒò', 'u': 'ūúǔù', 'ü': 'ǖǘǚǜ'}
def mark(s):
    m = re.fullmatch(r"([A-Za-z:üÜ]+)([1-5])", s)
    if not m: return s
    b, t = m[1].replace('u:', 'ü').replace('U:', 'Ü').replace('v', 'ü'), int(m[2])
    if t == 5: return b
    low = b.lower()
    if 'a' in low: i = low.index('a')
    elif 'e' in low: i = low.index('e')
    elif 'ou' in low: i = low.index('o')
    else:
        v = [k for k, c in enumerate(low) if c in 'iouü']
        if not v: return b
        i = v[-1]
    c = MARK[low[i]][t - 1]
    return b[:i] + (c.upper() if b[i].isupper() else c) + b[i + 1:]

# Chosen by hand. These win over everything else.
FIRST = dict(l.rstrip('\n').split('\t') for l in open(ROOT + '/tools/readings.tsv', encoding='utf-8') if l[0] != '#')

def clean(g):
    if re.match(r'(CL:|also pr\.|Taiwan pr\.|see also )', g): return ''
    g = re.sub(r'\s*\((Taiwan|also|old|Tw|Beijing)? ?pr\. [^)]*\)', '', g)
    g = re.sub(r'\((bound form|coll\.|literary|dialect|loanword|idiom|onom\.)\)\s*', '', g)
    g = re.sub(r'\s*\((idiom|loanword)\)', '', g)
    g = re.sub(r'[㐀-鿿𠀀-𯿿·，]+\|([㐀-鿿𠀀-𯿿·，]+)', r'\1', g)
    g = re.sub(r'\[[A-Za-z0-9:,· ]+\]', '', g)
    g = re.sub(r'\s*\(CL:[^)]*\)', '', g)
    return g.replace("~'s", "'s").strip()

# "Grandma" is also slang for a part of the body. Such a side meaning stays away from a card, unless the word means nothing else.
SIDE = re.compile(r'\([^()]*\b(?:slang|coll\.|vulgar|derog\.|fig\.|euphemism|old|expletive|rude)[^()]*\)')
SEX = re.compile(r'\b(?:boob\w*|breasts?|tits?|cunt|fuck\w*|cock|dick|dickhead|penis|vaginal?|shit|whore|slut|bitch|asshole|horny|masturbate|orgasm|semen|blowjob|sexual intercourse|(?:have|having) sex|sexuality|prostitutes?|genitals?|genitalia)\b')
def decent(gl):
    kept = [g for g in gl if not (SIDE.search(g) and SEX.search(re.sub(r'\([^()]*\)', '', g)))]
    return kept if any(clean(g) for g in kept) else gl

rows = []
for line in gzip.open(SRC, 'rt', encoding='utf-8'):
    m = re.match(r'(\S+) (\S+) \[([^\]]*)\] /(.*)/\s*$', line)
    if m and not line.startswith('#'): rows.append((m[1], m[2], m[3], decent(m[4].split('/'))))

VAR = re.compile(r'(?:\w+ )*variant of ([^\[|]+)(?:\|([^\[]+))?\[([^\]]+)\]')
def is_var(g): return bool(VAR.match(g))
by_trad = collections.defaultdict(list)
for t, s, p, g in rows: by_trad[t].append((p, g))

groups = collections.defaultdict(lambda: collections.OrderedDict())
def add(key, p, glosses):
    d = groups[key].setdefault(p, [])
    for g in glosses:
        if g and g not in d: d.append(g)
for only_var in (False, True):
    for t, s, p, g in rows:
        real = [clean(x) for x in g if not is_var(x)]
        if bool([x for x in real if x]) == only_var: continue
        if only_var:
            for x in g:
                m = VAR.match(x)
                if not m: continue
                for q, h in by_trad.get(m[1], []):
                    if q.lower() == m[3].lower(): real += [clean(y) for y in h if not is_var(y)]
            if not any(real): real = [clean(x) for x in g]
        add(s, p, real)
        if t != s: add(t, p, real)

FOUND = set()
def score(key, p, gl):
    """Lower comes first."""
    s, first = 0, gl[0] if gl else ''
    if re.match(r'surname ', first): s += 60
    elif p[:1].isupper(): s += 25
    if re.match(r'(used in|see |old |archaic|abbr\. for|unofficial)', first): s += 30
    if FIRST.get(key) == ''.join(mark(x) for x in p.split()): s -= 1000; FOUND.add(key)
    if len(key) == 1 and COMMON.get(key) == p: s -= 200
    if len(key) > 1 and p.endswith('5'): s -= 5
    return s - min(len(gl), 6)

# Short, plain meanings for the most common single characters (written for this app).
SHORT = {}
for line in open(ROOT + '/tools/common.tsv', encoding='utf-8'):
    k, g = line.rstrip('\n').split('\t')
    k, _, py = k.partition(' ')
    SHORT[k, py] = g

def pieces(gl):
    for g in gl:
        inner = re.fullmatch(r'\(([^()]*)\)', g)
        g = inner[1] if inner else re.sub(r'\s*\([^()]*\)', '', g)
        for x in g.split('; '):
            if x.strip(' ;,'): yield x.strip(' ;,')

def short(gl, most, chars):
    out, n = [], 0
    all = list(pieces(gl))
    for x in all:
        # In this dictionary it nearly always means "happy", an old use of the word.
        if x == 'gay' and len(all) > 1: continue
        size = len(re.sub('^(slang|rude): ', '', x))
        if x in out or (out and n + size > chars): continue
        out.append(x); n += size + 2
        if len(out) == most: break
    return ', '.join(out).replace('?, ', '? ')

def follow(gl, depth=0):
    """Replace "see 西安市" by what 西安市 means."""
    out = []
    for g in gl:
        m = re.match(r'(?:see|abbr\. for) ([㐀-鿿]+)$', g)
        t = groups.get(m[1]) if m and depth < 2 else None
        out += follow(next(iter(t.values())), depth + 1) if t else [g]
    return out

SLANG = re.compile(r'\((?:(?:Internet|LGBT|soccer) )?slang\)\s*')
RUDE = re.compile(r'\((?:highly |often |usually )?(?:vulgar|derog\.|derogatory|offensive|pejorative|taboo curse)\)\s*')
def tidy(g):
    """Slang and rude meanings say what they are."""
    text = RUDE.sub('', SLANG.sub('', g))
    if not re.sub(r'\([^()]*\)', '', text).strip(' ;,'): return text
    return 'rude: ' + text if RUDE.search(g) else 'slang: ' + text if SLANG.search(g) else g

lines = []
for key, d in groups.items():
    if not re.search(r'[㐀-鿿]', key): continue
    items = [(p, gl) for p, gl in d.items() if gl]
    items.sort(key=lambda x: score(key, *x))
    for o, (p, gl) in enumerate(items[:6]):
        syl = [mark(x) for x in p.split()]
        gl = [tidy(g) for g in follow(gl)]
        full, part = short(gl, 3, 70), short(gl, 2, 26) if len(key) == 1 else ''
        c = SHORT.get((key, syl[0])) or (SHORT.get((key, '')) if o == 0 else None)
        if c: full, part = c.replace(';', ','), c.split(';')[0]
        lines.append((key.encode(), o, '\t'.join((key, ' '.join(syl), full, part))))
lines.sort()
assert FOUND == set(FIRST), f'no such reading: {set(FIRST) - FOUND}'
os.makedirs(os.path.dirname(OUT), exist_ok=True)
with open(OUT, 'w', encoding='utf-8', newline='\n') as f:
    for _, _, l in lines: f.write(l + '\n')
print(len(lines), 'rows,', os.path.getsize(OUT) // 1024, 'KB')
