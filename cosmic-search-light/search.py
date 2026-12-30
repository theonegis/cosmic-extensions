"""Local providers. Only the UI's explicit activation path opens a result."""
import ast
from dataclasses import dataclass
from decimal import Decimal, localcontext
import operator
from pathlib import Path
import re
import shlex
import shutil
import subprocess
import unicodedata

from gi.repository import Gio, GLib

MODES = {
    'all': ('全部', 'edit-find-symbolic', ''),
    'apps': ('应用', 'view-grid-symbolic', 'a'),
    'files': ('文件', 'folder-symbolic', 'f'),
    'calc': ('计算器', 'accessories-calculator-symbolic', '='),
    'run': ('运行命令', 'system-run-symbolic', 'r'),
}


@dataclass
class Result:
    title: str
    source: str
    icon: object
    kind: str
    value: object
    detail: str = ''


def parse(text, selected='all'):
    text = text.lstrip()
    if text.startswith(('=', '＝')):
        return 'calc', text[1:].strip()
    token = re.match(r'^([afr])\s+', text, re.I)
    if token:
        return {'a': 'apps', 'f': 'files', 'r': 'run'}[token[1].lower()], text[token.end():].strip()
    return selected, text.strip()


def command(text):
    args = shlex.split(text)
    if not args or not args[0]:
        raise ValueError('请输入程序名称')
    if args[0].startswith("~"):
        args[0] = str(Path(args[0]).expanduser())
    return args


def calculate(text):
    # A bounded arithmetic grammar, with no eval, names, calls or attributes.
    expr = unicodedata.normalize('NFKC', text).translate(str.maketrans('×÷−', '*/-')).replace('^', '**')
    if len(expr) > 192 or not re.fullmatch(r'[0-9.()+*/% \-]+', expr):
        raise ValueError
    tree = ast.parse(expr, mode='eval')
    ops = {ast.Add: operator.add, ast.Sub: operator.sub, ast.Mult: operator.mul,
           ast.Div: operator.truediv, ast.Mod: operator.mod, ast.Pow: operator.pow}

    def visit(node):
        if isinstance(node, ast.Constant) and type(node.value) in (float, int):
            return Decimal(ast.get_source_segment(expr, node))
        if isinstance(node, ast.UnaryOp) and isinstance(node.op, (ast.UAdd, ast.USub)):
            val = visit(node.operand)
            return -val if isinstance(node.op, ast.USub) else val
        if isinstance(node, ast.BinOp) and type(node.op) in ops:
            a, b = visit(node.left), visit(node.right)
            if isinstance(node.op, ast.Pow) and abs(b) > 1000:
                raise ValueError
            return ops[type(node.op)](a, b)
        raise ValueError

    with localcontext() as ctx:
        ctx.prec = 28
        ctx.Emin, ctx.Emax = -999, 999
        val = visit(tree.body)
        return format(val.normalize(), 'f') if -20 <= val.adjusted() < 40 else str(val.normalize())


def file_command(query, home=None):
    home = Path.home() if home is None else home
    tool = shutil.which('fdfind') or shutil.which('fd')
    if not tool:
        raise ValueError('需要安装 fd-find 才能搜索文件')
    root = home
    pattern = query
    if query.startswith(('"', "'")) or ' ' in query:
        # Preserve regex escapes such as \. when parsing a trailing directory.
        parts = [s[1:-1] if s.startswith(('"', "'")) else s
                 for s in shlex.split(query, posix=False)]
        if len(parts) == 1:
            pattern = parts[0]
        elif len(parts) > 1:
            candidate = home / Path(parts[-1]).expanduser()
            if candidate.is_dir() or parts[-1].startswith(('~/', '/', './')):
                pattern, root = ' '.join(parts[:-1]), candidate
    if not pattern:
        raise ValueError('请输入文件名')
    flags = []
    if pattern.startswith('glob:'):
        flags, pattern = ['--glob'], pattern[5:]
    elif pattern.startswith('re:'):
        pattern = pattern[3:]
    elif pattern.startswith('^') or pattern.endswith('$'):
        pass
    elif '*' in pattern or '?' in pattern:
        flags = ['--glob']
    else:
        flags = ['--fixed-strings']
    if not pattern:
        raise ValueError('请输入文件名')
    return [tool, '--color', 'never', '--print0', '--max-results', '12', '--threads', '3',
            *flags, '--', pattern, str(root)]


def file_results(data):
    home = str(Path.home()) + '/'
    for line in data.split(b'\x00'):
        if not line:
            continue
        name = line.decode('utf-8', 'replace')
        path = Path(name)
        directory = name.endswith('/')
        icon = 'folder' if directory else Gio.content_type_get_icon(Gio.content_type_guess(path.name, None)[0])
        parent = str(path.parent)
        if parent.startswith(home):
            parent = '~/' + parent[len(home):]
        yield Result(path.name, '文件夹' if directory else '文件', icon, 'file', path, parent)


ALIASES = {
    'wechat': '微信 weixin wx', 'google-chrome': '谷歌浏览器 chrome',
    'com.system76.CosmicFiles': '文件管理器 files', 'com.system76.CosmicTerm': '终端 terminal',
    'com.system76.CosmicEdit': '文本编辑器', 'com.system76.CosmicSettings': '系统设置 settings',
    'com.system76.CosmicSettings.Wireless': 'wifi 无线网络', 'dev.warp.Warp': '终端',
    'local.cosmic.Appearance': 'dam 桌面外观管理器', 'wemeetapp': '腾讯会议',
}


def translations(info):
    file = GLib.KeyFile()
    try:
        file.load_from_file(info.get_filename(), GLib.KeyFileFlags.KEEP_TRANSLATIONS)
        return [file.get_locale_string('Desktop Entry', 'Name', locale) for locale in ('zh_CN', 'en')]
    except (GLib.Error, TypeError):
        return []


def pinyin(names):
    if not names or not shutil.which('uconv'):
        return {}
    try:
        result = subprocess.run(['uconv', '-x', 'Han-Latin; Latin-ASCII; Lower'],
                                input='\n'.join(names), capture_output=True, text=True,
                                timeout=1, check=True)
    except (OSError, subprocess.SubprocessError):
        return {}
    return {key: (line.replace(' ', ''), ''.join(w[0] for w in line.split()))
            for key, line in zip(names, result.stdout.splitlines())}


def normalize(text):
    return unicodedata.normalize('NFKC', text).casefold()


class Catalog:
    def __init__(self):
        self.apps = []
        self.applications = {}
        for info in Gio.AppInfo.get_all():
            ident = (info.get_id() or '').removesuffix('.desktop')
            page = ident.startswith('com.system76.CosmicSettings.')
            if not info.should_show() and not page:
                continue
            names = [info.get_display_name(), info.get_name(), *translations(info)]
            title = names[2] if page and len(names) > 2 else names[0]
            labels = [*names, ident.rsplit('.', 1)[-1], *ALIASES.get(ident, '').split()]
            labels += list(info.get_keywords() or [])
            item = Result(title, '系统设置' if page else '应用', info.get_icon() or 'application-x-executable',
                          'app', info)
            if not page and info.get_id():
                self.applications[info.get_id()] = item
            self.apps.append((item, {normalize(x) for x in labels if x}))
        self.transliterated = False

    def add_pinyin(self):
        if self.transliterated:
            return
        self.transliterated = True
        han = dict.fromkeys(part for _, names in self.apps for name in names
                            for part in re.findall(r'[一-鿿]{2,}', name))
        variants = pinyin(list(han))
        for _, names in self.apps:
            parts = {part for name in names for part in re.findall(r'[一-鿿]{2,}', name)}
            names.update(v for key in parts for v in variants.get(key, ()))

    def search(self, query, apps_only=False, limit=12):
        terms = normalize(query).split()
        if not terms:
            return []
        if query.isascii() and len(query) >= 2:
            self.add_pinyin()
        matches = []
        for item, names in self.apps:
            if apps_only and item.source != '应用':
                continue
            scores = [min((0 if n == term else 1 if n.startswith(term) else 2
                           for n in names if term in n), default=10) for term in terms]
            if max(scores) < 10:
                title = normalize(item.title)
                rank = 0 if title == ' '.join(terms) else 1 if title.startswith(terms[0]) else 2
                matches.append((rank, sum(scores), item.source != '应用', len(item.title), item.title, item))
        return [m[-1] for m in sorted(matches, key=lambda m: m[:-1])[:limit]]
