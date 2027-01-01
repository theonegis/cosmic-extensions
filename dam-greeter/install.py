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


def main():
    cli=argparse.ArgumentParser()
    action=cli.add_mutually_exclusive_group()
    action.add_argument('--apply',action='store_true')
    action.add_argument('--restore',action='store_true')
    args=cli.parse_args()
    if args.apply or args.restore:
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
    if not all(os.access('/usr/bin/'+name,os.X_OK) for name in
               ['start-cosmic','cosmic-comp','cosmic-greeter','cosmic-greeter-start']):
        raise SystemExit('缺少原版会话或登录程序')
    user=pwd.getpwuid(int(os.environ.get('SUDO_UID',os.getuid())))
    if user.pw_uid==0:
        raise SystemExit('请从桌面用户终端使用 sudo')
    data={name:(ROOT/'build'/name).read_bytes() for name in ['dam-greeter','wallpaper.jpg']}
    data.update(start=(ROOT/'start').read_bytes(),user=(user.pw_name+'\n').encode())
    if not data['wallpaper.jpg'].startswith(b'\xff\xd8') or not data['dam-greeter'].startswith(b'\x7fELF'):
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
    for name,payload in data.items():
        write(BASE/name,payload,0o755 if name in ('start','dam-greeter') else 0o644)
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
