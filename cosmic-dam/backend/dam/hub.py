"""Lazy GUI pages. Reuse the CLI and task catalog, no second service registry."""
import json
import subprocess
from pathlib import Path
from . import system, policy, widgets, shortcuts, native_blur
from .engine import Manager, FAMILIES, put

PROFILES = {'qq':'qq','chatgpt':'chatgpt','wemeetapp':'wemeetapp',
            'aurora-pdf':'aurora-pdf','ai.storyteller.wordcraft':'wordcraft'}
WPS = ('wps-office-wps','wps-office-et','wps-office-wpp','wps-office-pdf')
FLAGS = {
    'native-blur': ('.config/blur-app-shell/disable-native','应用磨砂','停用后保留已有配置，Warp 仍使用独立扩展修复四角。'),
    'overview': ('.config/disable-cosmic-icon-fix','独立工作区预览','实时缩略图、拖动重排、12px 窗口圆角，重新登录生效'),
    'files-desktop': ('.config/disable-cosmic-desktop-icons','独立桌面图标','图标排列和桌面菜单，重新登录生效'),
    'panel-frost': ('.config/disable-cosmic-panel-frost','面板弹窗磨砂','弹窗内容与磨砂同时显示，重新登录生效'),
    'wps-cursor': ('.local/lib/wps-xwayland/cursor.so.disabled','系统光标','用系统光标替换 WPS 自绘指针'),
    'wps-options': ('.local/lib/wps-xwayland/options.so.disabled','选项窗口主题','统一文字、表格、演示的旧版 Qt 控件'),
}
for name in PROFILES.values():
    FLAGS[name]=('.config/desktop-appearance-manager/paused/'+name, '专项维护','暂停只停止自动修复，保留现有设置')


def action(label,*args,confirm='',kind='change',number=None):
    return dict(label=label,args=args,confirm=confirm,kind=kind,number=number)


def row(group,title,desc,*actions,status='',icon='',key=''):
    return dict(group=group,title=title,desc=desc,status=status,icon=icon,key=key,
                actions=[a for a in actions if a])


def flag(home,name):
    rel,title,_=FLAGS[name]
    disabled=(home/rel).exists()
    label=('启用' if disabled else '停用')+title
    return action(label,'hub','flag',name,'on' if disabled else 'off',
                  confirm='' if disabled else FLAGS[name][2],kind='toggle')


def marker(home,name,on):
    if name not in FLAGS:
        raise ValueError('未知开关')
    path=home/FLAGS[name][0]
    if (path.is_symlink() or not path.parent.resolve().is_relative_to(home.resolve())
            or (path.exists() and (not path.is_file() or path.stat().st_size))):
        raise ValueError('标记文件有自定义内容，已保留')
    if on:
        path.unlink(missing_ok=True)
    else:
        put(path,b'')


def category(key):
    if key in system.RESIDENT:
        return 'live'
    return 'auto'


def task_buttons(key,state):
    if state in ('未安装','无法连接'):
        return []
    resident=key in system.RESIDENT
    enabled=state in ('已启用','异常待确认')
    if key=='memory':
        return [action('暂停记忆' if enabled else '启用记忆','disable' if enabled else 'enable',key),
                action('查看状态','logs',key,kind='view')]
    actions=[]
    if not resident:
        actions.append(action('立即检查','run',key))
    if state!='运行中':
        title=('停止并停用' if resident else '暂停维护') if enabled else ('启动并启用' if resident else '启用维护')
        actions.append(action(title,'disable' if enabled else 'enable',key,
            confirm=system.TASKS[key][2] if enabled or key in system.ROOT_TASKS else ''))
    actions.append(action('查看日志','logs',key,kind='view'))
    return actions


def tasks(home,page):
    keys=[k for k in system.TASKS if category(k)==page]
    states=system.status(keys=keys)
    if page=='live':
        for name in ('overview','files-desktop','panel-frost'):
            rel,title,desc=FLAGS[name]
            yield row('独立桌面扩展',title,desc,flag(home,name),
                      status='已停用' if (home/rel).exists() else '允许加载')
        blur=[action('打开设置','blur-app-shell',kind='launch')]
        status=''
        if (home/native_blur.BINARY).is_file():
            status='应用磨砂已停用' if (home/FLAGS['native-blur'][0]).exists() else '应用磨砂已启用'
            blur.extend([action('同步并检查','hub','blur','sync',kind='view'),flag(home,'native-blur')])
        yield row('交互设置','应用与面板磨砂','调节不透明度，首次接入后重启应用。',
                  *blur,status=status,icon='preferences-desktop-theme-symbolic')
        file=home/'.config/cosmic-search-light/frequent-count'
        value=file.read_text().strip() if file.is_file() else ''
        n=int(value) if value.isascii() and value.isdigit() and len(value)<4 and int(value)<=50 else 7
        yield row('交互设置','常用应用数量','Search Light 空搜索时显示，设为 0 可暂停记录',
                  action('保存','hub','count',number=n),icon='edit-find-symbolic')
        yield row('交互设置','隐私活动','查看录音、画面共享与已保存的授权',
                  action('查看权限','cosmic-privacy','--manage',kind='launch'),icon='security-high-symbolic')
    if page=='auto':
        keys.sort(key=lambda k:k in policy.P2)
    for key in keys:
        title,unit,desc=system.TASKS[key]
        state=states[key]
        if page=='live':
            group='交互设置' if key=='memory' else '用户服务'
        else:
            group='巡检与提醒' if key in policy.P2 else '自动维护'
        yield row(group,title,desc,*task_buttons(key,state),key=key+' '+unit,status=state)


def apps(home,only=None):
    m=Manager(home)
    records=m.discover(only)
    special=set(PROFILES)|{'wechat'}|set(WPS)
    tasks=set()
    if 'wechat' in records:
        tasks.add('wechat')
    if records.keys() & PROFILES.keys():
        tasks.add('app-profiles')
    states=system.status(keys=tasks) if tasks else {}
    def order(key):
        return (0 if key in special else 1 if key in m.data['pending'] else 2,records[key]['name'].casefold())
    for key in sorted(records,key=order):
        a=records[key]
        actions=[]
        state=m.label(key)
        desc=a['reason'] or a['family']
        if key in WPS:
            # The settings belong to one shared WPS process.
            if key!=next(k for k in WPS if k in records):
                continue
            flags=[k for k in ('wps-options','wps-cursor') if (home/FLAGS[k][0]).with_suffix('').is_file()]
            desc='文字、表格、演示与 PDF 共用启动器。完全退出 WPS 后生效。'
            desc+='  '.join(FLAGS[k][1]+('已停用' if (home/FLAGS[k][0]).exists() else '已启用') for k in flags)
            actions=[flag(home,k) for k in flags]+[action('候选窗日志','logs','fcitx-wps',kind='view'),
                action('检查候选窗插件','run','fcitx-wps',confirm='必要时编译并安装新版输入法模块。')]
            if flags:
                actions.append(action('检查主题与光标','run','wps-ui',confirm='按需重建 WPS 主题与光标，保留现有开关。'))
            state='共享设置'
        elif key in PROFILES:
            profile=PROFILES[key]
            if profile=='wordcraft':
                desc='WordCraft · Wayland 显示后端'
            state='已暂停' if (home/FLAGS[profile][0]).exists() else states['app-profiles']
            actions=[action('应用专项配置','hub','profile',profile,confirm=desc+'。仅更新此应用的配置。'),flag(home,profile)]
            if key in native_blur.CONTROL_APPS:
                layout=native_blur.controls(home,key)
                label={'3':'主窗口三键','2':'登录页两键','off':'应用原样','unknown':'自定义配置'}[layout]
                desc+='  ·  窗口装饰 · '+label
                if layout!='unknown':
                    for value,title in [('3','主窗口三键'),('2','登录页两键'),('off','恢复原样')]:
                        if value!=layout:
                            actions.append(action('窗口装饰 · '+title,'hub','controls',key,value,
                                confirm='请按原按钮数量选择。悬浮图标保留原点击区域。首次启用后请完全退出，再从应用列表启动。'
                                if value!='off' else '',kind='toggle'))
        elif key=="wechat":
            task=key
            state=states[task]
            desc=system.TASKS[task][2]
            actions=task_buttons(task,state)
        elif not a['reason']:
            mode=m.data['owned'].get(key,{}).get('mode','auto')
            desc+= '  ·  '+('自动适配' if mode=='auto' else mode)
            for choice,label in [('auto','自动适配'),('wayland','使用 Wayland'),('x11','使用 X11')]:
                if choice=='auto' or a['family'] in FAMILIES:
                    actions.append(action(label,'apply',key,'--mode',choice,
                                          confirm='更新此应用的用户启动项，下次启动时生效。'))
            if key in m.data['owned']:
                actions.append(action('撤销适配','undo',key,confirm='恢复 DAM 管理前的启动方式并暂停自动适配。'))
            elif key in m.data['skip']:
                actions.append(action('恢复扫描','resume',key))
            else:
                actions.append(action('忽略应用','ignore',key))
        actions.append(action('查看详情','hub','describe',key,kind='view'))
        title='WPS Office' if key in WPS else a['name']
        icon=a['fields'].get('Icon','')
        item=row('专项适配' if key in special else '其他应用',title,desc,*actions,
                  status=state,icon=icon if not icon.startswith('/') else '',key=' '.join(WPS) if key in WPS else key)
        item['id']=key
        yield item


def desktop(home):
    state=system.status(keys={'cards'})['cards']
    if state!='已启用':
        yield row('用户服务','桌面小组件服务','先启动服务，再添加或移除卡片。已保存的布局会保留。',
                  *task_buttons('cards',state),status=state)
    for key,on in widgets.cards(home).items():
        title,desc,icon=widgets.CARDS[key]
        toggle=action('移除' if on else '添加','hub','card',key,'off' if on else 'on')
        yield row('桌面卡片',title,desc,toggle if state=='已启用' else None,
                  status='已添加' if on else '未添加',icon=icon,key=key)


def panel(home):
    layout=widgets.Panel(home)
    names=widgets.applets(home)
    for zone,items in enumerate(layout.zones):
        for key in items:
            title=names.pop(key,widgets.NAMES.get(key,key))
            desc = '右键状态中心可固定、隐藏和排列图标，DAM 自动检查组件依赖' if key=='local.cosmic.StatusHub' else key
            yield row('顶栏'+widgets.ZONES[zone],title,desc,
                      action('卸载','hub','panel',key,'-1',confirm='仅从顶栏移除，保留程序、配置和后台服务。'),
                      key=key,icon='list-remove-symbolic')
    for key,title in sorted(names.items(),key=lambda kv:(kv[0] not in widgets.NAMES,kv[1])):
        if key.startswith('local.Colloid.'):
            continue
        group='可加载的扩展' if key in widgets.NAMES else '其他已安装小程序'
        preferred=next((i for i,v in enumerate(widgets.ORDER) if key in v),2)
        actions=[action('加入'+widgets.ZONES[z],'hub','panel',key,str(z)) for z in dict.fromkeys([preferred,0,1,2])]
        yield row(group,title,key,*actions,key=key,icon='list-add-symbolic')


def keys(home):
    path=home/'.config/cosmic'/shortcuts.ENTRY
    live=shortcuts.parse(path.read_text() if path.exists() else '{}')
    for group,(mods,_,options) in shortcuts.GROUPS.items():
        section, key = '跨屏移动', '方向键'
        if group=='digits':
            section, key = '工作区', '0–9'
        elif group=='fullscreen':
            section, key = '工作区', 'F'
        elif group in shortcuts.WINDOW_KEYS:
            section = '窗口位置'
        elif group in shortcuts.SHOT_KEYS:
            section, key = '截图', 'S'
        elif group in shortcuts.APP_KEYS:
            key=shortcuts.APP_KEYS[group][1]
            section, key = '应用启动', {'Return':'Enter','space':'Space'}.get(key,key.upper())
        title=' + '.join((*mods, key))
        mode=shortcuts.group_mode(live,group,home)
        choices=[action(label,'hub','keys',group,choice,confirm=f'{title} 将改为「{label}」。')
                 for choice,label in options.items() if choice!=mode]
        item=row(section,title,options.get(mode,'未设置或使用其他绑定'),
                 *choices,icon='input-keyboard-symbolic',key=group)
        item['menu']='更改'
        yield item
    from . import caps
    try:
        preset=json.loads(caps.read(home/caps.PRESET) or b'[]')
        outputs={tuple(k['code'] for k in r['input_combination']): r.get('output_symbol')
                 for r in preset if r.get('target_uinput')=='keyboard'}
    except (ValueError,OSError,TypeError,KeyError,AttributeError):
        outputs={}
    for code,letter in caps.CLIPBOARD.items():
        ready=all(outputs.get((side,code))==caps.clipboard_macro(caps.SUPERS[side],var,letter)
                  for side,var in caps.BUILTIN_VARS.items())
        yield row('键盘映射',f'Super + {letter}',f'向当前应用发送 Ctrl + Shift + {letter}，由应用决定操作。',
                  status='已配置' if ready else '待配置',icon='input-keyboard-symbolic')
    trigger=live.get((frozenset(['Ctrl']),'space'))
    try:
        data=caps.read(home/caps.FCITX)
        state='默认配置' if data is None else ('已启用' if caps.trigger(data)==data else '未设置')
    except (ValueError,OSError):
        state='需检查'
    if trigger and trigger[0]!=('Disable',):
        state='快捷键冲突'
    yield row('输入法','Ctrl + Space','由 Fcitx 5 切换输入法，Caps 短按也使用此组合。',
              status=state,icon='input-keyboard-symbolic')
    yield row('组合方案','跨屏与工作区快捷键','设置三组跨屏方向键，工作区数字键从 0 开始。',
              action('应用方案','hub','keys','all','recommended',
                     confirm='仅更新跨屏和工作区共 22 个快捷键，保留应用启动设置。'))


def tools(home):
    yield row('应用与外观','统一应用图标尺寸','按 Colloid 标准检查并补齐应用图标',
              action('立即统一','hub','icons','sync'),action('预检','hub','icons','check',kind='view'),
              action('托管清单','hub','icons','status',kind='view'),icon='view-app-grid-symbolic')
    yield row('应用与外观','扫描新应用','检查启动项、字体和光标，同步应用、主题和托盘图标，保留手动修改',
              action('扫描','scan'),icon='edit-find-symbolic')
    yield row('检查与记录','扩展状态','检查系统组件、独立扩展和应用适配的安装状态',
              action('查看清单','patches',kind='view'),icon='emblem-system-symbolic')
    yield row('检查与记录','桌面健康检查','核对字体、图标、输入设备与当前桌面配置',
              action('运行检查','status',kind='view'),icon='emblem-ok-symbolic')
    yield row('检查与记录','性能巡检','只读检查后台负载、启动与电源状态',
              action('检查性能','inspect-performance',kind='view'),icon='utilities-system-monitor-symbolic')
    yield row('检查与记录','视觉回归','在隔离桌面对比面板磨砂和桌面重命名画面',
              action('开始测试','visual',kind='view'),action('建立基准','visual','--baseline',
              confirm='测试通过后将替换现有对照基准。',kind='view'),icon='camera-photo-symbolic')
    yield row('检查与记录','适配记录','查看最近的应用适配操作与受管文件',
              action('查看记录','events',kind='view'),action('生成清单','inventory',kind='view'),icon='document-open-recent-symbolic')
    yield row('检查与记录','手动恢复点','高风险操作前按需创建，可能占用数 GB 空间',
              action('查看列表','snapshots',kind='view'),action('创建恢复点','snapshot',confirm='保存受管配置与程序的当前状态。',kind='view'),icon='document-save-symbolic')


def main(args):
    home=Path.home()
    match args:
        case [page] if page in ('apps','desktop','panel','tools','live','auto','keys'):
            makers={'apps':apps,'desktop':desktop,'panel':panel,'tools':tools,'keys':keys}
            rows=makers[page](home) if page in makers else tasks(home,page)
            print(json.dumps(list(rows),ensure_ascii=False))
            return
        case ['keys',group,mode]:
            with Manager(home).locked():
                shortcuts.configure(home,group,mode)
        case ['panel',key,zone]:
            with Manager(home).locked():
                widgets.Panel(home).edit(key,int(zone))
        case ['card',key,state] if state in ('on','off'):
            if system.status(keys={'cards'})['cards']!='已启用':
                raise ValueError('请先启动桌面小组件服务')
            widgets.card(home,key,state=='on')
        case ['flag',name,state] if state in ('on','off'):
            marker(home,name,state=='on')
        case ['count',n] if n.isdecimal() and 0<=int(n)<=50:
            put(home/'.config/cosmic-search-light/frequent-count',f'{int(n)}\n'.encode())
        case ['profile',name] if name in PROFILES.values():
            with Manager(home).locked():
                policy.Policy(home).app_profiles(name)
        case ['controls',key,layout]:
            with Manager(home).locked():
                native_blur.set_controls(home,key,layout)
            print('窗口装饰已更新。已接入的窗口下次重绘时生效，首次接入请重新启动应用。')
            return
        case ['blur','sync']:
            with Manager(home).locked():
                print('仅同步启动入口。实际效果取决于应用的 Wayland 支持。')
                print('\n'.join(native_blur.sync(home)))
            return
        case ['apps',key]:
            print(json.dumps(list(apps(home,key)),ensure_ascii=False))
            return
        case ['describe',key]:
            m=Manager(home)
            if key not in m.discover(key):
                raise ValueError('应用已移除')
            print('\n'.join(m.describe(key)))
            return
        case ['icons',op] if op in ('sync','check','status'):
            subprocess.run([home/'.local/bin/unite-app-icons',op],check=True)
            return
        case _:
            raise ValueError('未知的管理操作')
    print('设置已更新')
