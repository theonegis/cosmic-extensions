"""Absolute Icon= support. Never interpret, tokenize or execute an Exec= value."""
from dataclasses import dataclass
import hashlib
from pathlib import Path
import re
import stat
import tempfile

HEADER = re.compile(rb'(?m)^[ \t]*\[([^\]\r\n]+)\][ \t]*\r?$')
ICON = re.compile(rb'(?m)^[ \t]*Icon[ \t]*=[ \t]*([^\r\n]*?)[ \t]*\r?$')


def sha(blob):
    return hashlib.sha256(blob).hexdigest()


def field(blob):
    # Work with byte offsets. ConfigParser serialization loses comments, key order,
    # whitespace and CRLF, and can accidentally touch Desktop Action sections.
    groups = list(HEADER.finditer(blob))
    indices = [i for i,g in enumerate(groups) if g[1] == b'Desktop Entry']
    if len(indices) != 1:
        raise ValueError('启动项主分组不唯一')
    i = indices[0]
    end = groups[i+1].start() if i+1 < len(groups) else len(blob)
    matches = list(ICON.finditer(blob, groups[i].end(), end))
    if len(matches) != 1:
        raise ValueError('主图标字段不唯一')
    return matches[0]


def replace(blob, value):
    a, b = field(blob).span(1)
    if any(c in value for c in '\r\n\0'):
        raise ValueError('图标路径无效')
    return blob[:a] + value.encode() + blob[b:]


def icon_path(blob):
    raw = field(blob)[1].decode()
    if not raw.startswith('/'):
        return None
    # A desktop string is not shell syntax. Spaces may be literal or escaped.
    decoded = re.sub(r'\\([s\\])', lambda m: ' ' if m[1]=='s' else '\\', raw)
    return Path(decoded)


def read(p):
    if not p.is_file() or p.stat().st_size > 524288:
        raise ValueError('启动项过大或不可读')
    return p.read_bytes()


def write(path, expected, data, mode):
    """Compare with the exact version inspected before writing a local copy."""
    if path.is_symlink() or (read(path) if path.exists() else None) != expected:
        raise ValueError('启动项已变化，保留当前文件')
    if data == expected:
        return
    if data is None:
        path.unlink()
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=path.parent) as folder:
        tmp = Path(folder)/'entry'
        tmp.write_bytes(data)
        tmp.chmod(mode)
        if expected is None:
            path.hardlink_to(tmp)
        else:
            if path.is_symlink() or read(path) != expected:
                raise ValueError('启动项已变化，保留当前文件')
            tmp.replace(path)


@dataclass
class Entry:
    key: str
    path: Path
    data: bytes
    local: Path
    current: bytes | None
    personal: bool
    mode: int

    @property
    def alias(self):
        return 'unite-app-icons-' + sha(self.key.encode())[:24]

    def apply(self, records, backup):
        if self.personal:
            backup.mkdir(parents=True, exist_ok=True)
            original = backup/(sha(self.data)+'.desktop')
            if not original.exists():
                write(original, None, self.data, 0o600)
            if read(original) != self.data:
                raise ValueError('启动项备份异常')
        elif read(self.path) != self.data:
            raise ValueError('系统启动项已更新，稍后重试')
        new = replace(self.data, self.alias)
        write(self.local, self.current, new, self.mode)
        records[self.key] = dict(hash=sha(new), personal=self.personal,
                                 backup=sha(self.data) if self.personal else '',
                                 source=str(self.path), alias=self.alias)
        return new != self.current


def inspect(key, path, local, previous, backup):
    if local.is_symlink():
        raise ValueError('个人启动项为符号链接')
    current = read(local) if local.exists() else None
    if previous and current is not None:
        if sha(current) != previous['hash']:
            raise ValueError('保留手动修改的启动项')
        if previous['personal']:
            path = local
            data = read(backup/(previous['backup']+'.desktop'))
            if sha(data) != previous['backup']:
                raise ValueError('个人启动项备份异常')
        else:
            data = read(path)
    else:
        data = read(path)
    personal = path == local
    mode = stat.S_IMODE(local.stat().st_mode) & 0o777 if current is not None else 0o644
    return Entry(key, path, data, local, current, personal, mode)


def undo(key, local, rec, backup):
    if local.is_symlink():
        raise ValueError('保留启动项链接')
    if not local.exists():
        return
    current = read(local)
    if sha(current) != rec['hash']:
        raise ValueError('保留手动修改的启动项及图标')
    restored = None
    if rec['personal']:
        restored = read(backup/(rec['backup']+'.desktop'))
        if sha(restored) != rec['backup']:
            raise ValueError('个人启动项备份异常')
    write(local, current, restored, local.stat().st_mode & 0o777)


def refresh_dam(manager, key):
    """DAM alone writes its own launchers and recorded checksums, under its lock."""
    item = manager.data['owned'][key]
    user = manager.target(key)
    if manager.entries[key]['reason'] or user.is_symlink() or not user.is_file():
        return
    current = read(user)
    if sha(current) != item['hash']:
        return
    wanted = manager.render(key, item['mode'])
    if current == wanted:
        return
    if replace(current, field(wanted)[1].decode()) != wanted:
        raise ValueError('DAM 另有启动参数更新，留待下次扫描')
    manager.apply(key, item['mode'])
    manager.save()
    return True
