"""Replace only the verified COSMIC greetd command. Never restart a session."""
import argparse
import os
from pathlib import Path
import pwd
import re
import stat
import subprocess as sp
import tempfile
import tomllib

ROOT=Path(__file__).resolve().parent
BASE=Path('/usr/local/lib/dam-greeter')
CONF=Path('/etc/greetd/cosmic-greeter.toml')
STOCK='cosmic-greeter-start'
ENTRY=str(BASE/'start')
RETIRE=ROOT.parent/'cosmic-dam/backend/system/restore-greeter.py'


def rewrite(text, old, new):
    config=tomllib.loads(text)
    session=config['default_session']
    if session['command']!=old or session.get('user')!='cosmic-greeter':
        raise ValueError('保留其他登录配置')
    session['command']=new
    data,count=re.subn(r'(?m)^(\s*command\s*=\s*)"'+re.escape(old)+'"',lambda m:m[1]+'"'+new+'"',text)
    if count!=1 or tomllib.loads(data)!=config:
        raise ValueError('无法安全更新登录配置')
    return data


def write(path,data,mode):
    if path.is_symlink():
        raise ValueError('拒绝覆盖符号链接')
    with tempfile.NamedTemporaryFile(dir=path.parent,delete=False) as f:
        f.write(data)
        f.flush()
        os.fchmod(f.fileno(),mode)
        os.fsync(f.fileno())
    os.replace(f.name,path)


def verify_owned(path):
    meta=path.lstat()
    if not stat.S_ISREG(meta.st_mode) or meta.st_uid!=os.geteuid() or meta.st_mode&0o022:
        raise ValueError('拒绝使用链接、非管理员所有或可被其他用户修改的程序')


def preflight(exe):
    # Run only the no-display self-check as the dedicated greeter account.
    sp.run(['/usr/sbin/runuser','-u','cosmic-greeter','--','/usr/bin/env','-i',
            'HOME='+pwd.getpwnam('cosmic-greeter').pw_dir,'PATH=/usr/bin:/bin',exe,'--check'],
           cwd='/',check=True,timeout=10)


def replace_binary(candidate):
    current=BASE/'dam-greeter'
    previous=BASE/'dam-greeter.previous'
    verify_owned(candidate)
    preflight(candidate)
    if current.exists() or current.is_symlink():
        verify_owned(current)
        if current.read_bytes()==candidate.read_bytes():
            return
        # Keep the original, working frontend until explicit rollback.
        if previous.exists() or previous.is_symlink():
            verify_owned(previous)
        else:
            os.link(current,previous)
    os.replace(candidate,current)


def rollback():
    previous=BASE/'dam-greeter.previous'
    verify_owned(previous)
    preflight(previous)
    os.replace(previous,BASE/'dam-greeter')


def upgrade(binary):
    with tempfile.TemporaryDirectory(dir=BASE) as tmp:
        stage=Path(tmp)
        stage.chmod(0o711)
        exe=stage/'dam-greeter'
        write(exe,binary,0o755)
        replace_binary(exe)


def install_frontend(binary, user):
    # Only the palette can be updated by the desktop account. The directory
    # and executable stay root-owned. Never run a candidate frontend as root.
    greeter = pwd.getpwnam('cosmic-greeter')
    with tempfile.TemporaryDirectory(dir=BASE) as tmp:
        stage = Path(tmp)
        stage.chmod(0o711)
        exe = stage/'dam-greeter'
        colors = stage/'palette'
        write(exe,binary,0o755)
        write(colors,b'',0o640)
        os.chown(colors,user.pw_uid,greeter.pw_gid)
        def run(account, flag):
            sp.run(['/usr/sbin/runuser','-u',account.pw_name,'--','/usr/bin/env','-i',
                    'HOME='+account.pw_dir,'PATH=/usr/bin:/bin',exe,flag],
                   cwd='/',check=True,timeout=10)
        run(user,'--sync-theme')
        if colors.stat().st_size != 7:
            raise ValueError('配色不完整，未更新')
        replace_binary(exe)
        os.replace(colors,BASE/'palette')


def main():
    cli=argparse.ArgumentParser()
    action=cli.add_mutually_exclusive_group()
    action.add_argument('--apply',action='store_true')
    action.add_argument('--update-theme',action='store_true')
    action.add_argument('--upgrade',action='store_true')
    action.add_argument('--rollback',action='store_true')
    action.add_argument('--restore',action='store_true')
    args=cli.parse_args()
    if any(vars(args).values()):
        if os.geteuid()!=0:
            raise SystemExit('需要管理员权限')
    if CONF.is_symlink() or BASE.is_symlink():
        raise SystemExit('路径异常')
    os.environ['PATH']='/usr/sbin:/usr/bin:/sbin:/bin'
    text=CONF.read_text()
    command=tomllib.loads(text)['default_session']['command']
    if args.restore:
        if command!=STOCK:
            write(CONF,rewrite(text,ENTRY,STOCK).encode(),stat.S_IMODE(CONF.stat().st_mode))
        print('已恢复原版登录命令，当前会话保持运行')
        return
    if args.upgrade or args.rollback:
        if (command!=ENTRY or tomllib.loads(text)['default_session'].get('user')!='cosmic-greeter'
                or BASE.stat().st_uid or BASE.stat().st_mode & 0o022):
            raise ValueError('仅支持已启用的 DAM 登录入口')
        if args.rollback:
            rollback()
            print('已恢复之前的 DAM 登录程序，当前会话保持运行。')
        else:
            verify_owned(BASE/'dam-greeter')
            binary=(ROOT/'build/dam-greeter').read_bytes()
            if not binary.startswith(b'\x7fELF'):
                raise ValueError('缺少有效程序')
            upgrade(binary)
            print('已更新登录程序，保留壁纸、默认用户、配色和登录命令。')
        return
    if not all(os.access('/usr/bin/'+name,os.X_OK) for name in
               ['start-cosmic','cosmic-comp','cosmic-greeter','cosmic-greeter-start']):
        raise SystemExit('缺少原版会话或登录程序')
    user=pwd.getpwuid(int(os.environ.get('SUDO_UID',os.getuid())))
    if user.pw_uid==0:
        raise SystemExit('请从桌面用户终端使用 sudo')
    binary=(ROOT/'build/dam-greeter').read_bytes()
    if not binary.startswith(b'\x7fELF'):
        raise ValueError('缺少有效程序')
    if args.update_theme:
        if (command!=ENTRY or tomllib.loads(text)['default_session'].get('user')!='cosmic-greeter'
                or BASE.stat().st_uid or BASE.stat().st_mode & 0o022
                or (BASE/'user').read_text().strip()!=user.pw_name
                or not (BASE/'wallpaper.jpg').is_file()):
            raise ValueError('仅支持当前用户已启用的 DAM Greeter')
        install_frontend(binary,user)
        print('登录配色已更新，保留当前壁纸、默认用户和登录命令。')
        return
    data={'wallpaper.jpg':(ROOT/'build/wallpaper.jpg').read_bytes()}
    data.update(start=(ROOT/'start').read_bytes(),user=(user.pw_name+'\n').encode())
    if not data['wallpaper.jpg'].startswith(b'\xff\xd8'):
        raise ValueError('缺少有效程序或壁纸')
    if command!=ENTRY:
        sp.run(['/usr/bin/python3','-I','-B',RETIRE],check=True)
        rewrite(text,command,ENTRY)
    if not args.apply:
        sp.run([ROOT/'build/dam-greeter','--check'],check=True)
        print('本机 COSMIC 会话、前端和壁纸检查通过')
        return
    BASE.mkdir(mode=0o755,exist_ok=True)
    if BASE.stat().st_uid or BASE.stat().st_mode & 0o022:
        raise ValueError('非管理员独占目录')
    install_frontend(binary,user)
    for name,payload in data.items():
        write(BASE/name,payload,0o755 if name=='start' else 0o644)
    sp.run(['/usr/sbin/runuser','-u','cosmic-greeter','--',BASE/'dam-greeter','--check'],check=True,cwd='/')
    if command!=ENTRY:
        if CONF.read_text()!=text:
            raise ValueError('登录配置已变化')
        sp.run(['/usr/bin/python3','-I','-B',RETIRE,'--apply'],check=True)
        before=CONF.read_text()
        updated=rewrite(before,STOCK,ENTRY)
        if CONF.read_text()!=before:
            raise ValueError('登录配置已变化')
        write(CONF,updated.encode(),stat.S_IMODE(CONF.stat().st_mode))
    if tomllib.loads(CONF.read_text())['default_session']['command']!=ENTRY:
        raise ValueError('登录命令未切换')
    print('已安装 DAM Greeter。保存工作后重启生效，当前会话未重启。')


if __name__=='__main__':
    main()
