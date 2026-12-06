#!/usr/bin/python3 -I
"""Upgrade an existing native v1.0.0 SV1 host without a release activation."""
import argparse
import contextlib
from datetime import datetime, timezone
import fcntl
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import tempfile


SOURCE = Path(__file__).resolve().parent
ROOT = Path('/srv/sloray')
STATE = Path('/var/lib/sloray-cd')
DEST = Path('/usr/local/libexec/sloray-cd')
NGINX = Path('/opt/ace/sites/blog/config/site/030-sloray-app.conf')
NGINX_BIN = '/usr/local/bin/nginx'
BACKUPS = Path('/var/backups')
BASELINE = '975eb44296eb236b91741cc74f5cfc9d2f41cf10'
UNITS = ('sloray@8080', 'sloray@8081', 'sloray-render', 'sloray-worker.timer')
RECEIVER = ('server.py', 'site-check.sh', 'ssh-gate')
INSTALLER = ('activate-release.sh', 'install-release.sh', 'rollout.sh', 'activation-journal.sh',
             'render-compat.sh', 'validate-release.py', 'release-layout.sh')


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def run(*args, output=False, check=True):
    return subprocess.run(args, check=check, timeout=40, text=True,
                          stdout=subprocess.PIPE if output else None)


def native_proxy(text):
    """Change only the transition blocks in the panel-owned app fragment."""
    if 'location = /__sloray_native {' not in text:
        for expression, replacement in (
            (r'^    set \$sloray_web_mode legacy;\n    set \$sloray_web_upstream http://127\.0\.0\.1:4321;\n'
             r'    if \(-f /srv/sloray/\.native-web\) \{\n        set \$sloray_web_mode native;\n'
             r'        set \$sloray_web_upstream http://sloray_api;\n    \}\n', ''),
            (r'location = /__sloray_web_mode \{', 'location = /__sloray_native {'),
            (r'return 200 "\$sloray_web_mode\\n";', r'return 200 "native\\n";'),
            (r'^        proxy_intercept_errors on;\n        error_page 404 = @sloray_feed_fallback;\n', ''),
            (r'^    location @sloray_feed_fallback \{\n        if \(-f /srv/sloray/\.native-web\) \{ return 404; \}\n'
             r'        proxy_pass http://127\.0\.0\.1:4321;\n    \}\n\n', ''),
            (r'proxy_pass \$sloray_web_upstream;', 'proxy_pass http://sloray_api;'),
        ):
            text, count = re.subn(expression, replacement, text, flags=re.M)
            require(count == 1, 'unexpected SV1 proxy layout; review the application fragment')
        text = re.sub(r'^    # (?:页面动态上游与模式标记|API、探针、安装/登录/登出与订阅固定|'
                      r'订阅与站点地图始终先问|不拦截 501|页面等动态请求按标记).*\n', '', text, flags=re.M)
    require(not any(marker in text for marker in ('4321', '.native-web', '$sloray_web_', '__sloray_web_mode')),
            'old routing still present in the native proxy fragment')
    require(re.search(r'location = /__sloray_native \{\s+if \(\$sloray_loopback = 0\) \{ return 403; \}', text)
            and 'return 200 "native\\n";' in text
            and re.search(r'location / \{\s+proxy_pass http://sloray_api;', text),
            'missing loopback-protected native probe or Axum route')
    return text


def existing(path):
    info = path.lstat()
    require(stat.S_ISREG(info.st_mode) and info.st_uid == 0 and not info.st_mode & 0o022,
            f'expected a root-owned regular file: {path}')
    return stat.S_IMODE(info.st_mode)


def replace(path, data, mode):
    with tempfile.NamedTemporaryFile(dir=path.parent, prefix='.sloray-prepare-', delete=False) as file:
        pending = Path(file.name)
    try:
        with pending.open('wb') as file:
            os.fchmod(file.fileno(), mode)
            file.write(data)
            file.flush()
            os.fsync(file.fileno())
        pending.replace(path)
    finally:
        pending.unlink(missing_ok=True)


def snapshot():
    return ((ROOT / 'current').resolve(strict=True), (ROOT / 'previous').resolve(strict=True),
            run('systemctl', 'show', '--value', '-p', 'InvocationID', *UNITS, output=True).stdout)


def receiver_files():
    for name in RECEIVER:
        yield DEST / name, SOURCE / name, 0o755
    for name in INSTALLER:
        mode = 0o755 if name in INSTALLER[:3] else 0o644
        yield DEST / 'installer' / name, SOURCE.parent / 'scripts' / name, mode


def locked(stack, path):
    existing(path)
    stream = stack.enter_context(path.open('r+'))
    fcntl.flock(stream, fcntl.LOCK_EX | fcntl.LOCK_NB)


def idle():
    for mode in ('production', 'rehearsal'):
        for stamp in (STATE / mode).glob('*/state.json'):
            if json.loads(stamp.read_text())['state'] not in ('queued', 'running'):
                continue
            unit = f'sloray-cd-{mode}-{stamp.parent.name}'
            state = run('systemctl', 'show', '--value', '-p', 'ActiveState', unit, output=True).stdout.strip()
            require(state in ('inactive', 'failed'), 'an SV1 delivery is already in progress')


def prepare(check_only):
    require(os.geteuid() == 0, 'use the existing root management connection')
    os.umask(0o077)
    with contextlib.ExitStack() as stack:
        for path in (STATE / 'production/.upload.lock', STATE / 'rehearsal/.upload.lock',
                     STATE / 'deployment.lock', ROOT / '.deploy.lock'):
            locked(stack, path)
        idle()
        before = snapshot()
        require(before[0] == ROOT / 'releases/v1.0.0' and (before[0] / 'COMMIT').read_text().strip() == BASELINE,
                'install the canonical native v1.0.0 baseline before updating SV1')
        require(not (ROOT / '.activation').exists() and not (ROOT / '.comment-cutover').exists(),
                'resolve the preceding activation before updating SV1')
        run(DEST / 'site-check.sh', 'health')
        run(DEST / 'site-check.sh', 'verify', ROOT / 'current')
        for operation in ('is-active', 'is-enabled'):
            require(run('systemctl', operation, '--quiet', 'sloray-web', check=False).returncode != 0,
                    'the obsolete Astro HTTP service is still active or enabled')
        mode = existing(NGINX)
        new_proxy = native_proxy(NGINX.read_text()).encode()
        changed = [(NGINX, new_proxy, mode)]
        for path, source, mode in receiver_files():
            changed.append((path, source.read_bytes(), mode))
        changed = [(p, data, mode) for p, data, mode in changed
                   if not p.exists() or existing(p) != mode or p.read_bytes() != data]
        run(NGINX_BIN, '-t')
        run('visudo', '-c')
        if check_only:
            print(f'PASS SV1 基线与权限预检，{len(changed)} 个文件待更新')
            return

        backup = Path(tempfile.mkdtemp(prefix='sloray-prepare-' + datetime.now(timezone.utc).strftime('%Y%m%dT%H%M%SZ-'), dir=BACKUPS))
        copies = {}
        # These files contain credentials. The backup directory is root-only.
        runtime_config = ROOT / 'shared/config.json'
        env_file = Path('/etc/sloray/api.env')
        existing(env_file)
        require(runtime_config.is_file() and not runtime_config.is_symlink(), 'invalid shared config')
        for path in (runtime_config, env_file):
            shutil.copy2(path, backup / path.name)
        for i, (path, _, _) in enumerate(changed):
            copies[path] = (backup / str(i), existing(path)) if path.exists() else None
            if copies[path]:
                shutil.copy2(path, copies[path][0])
        (backup / 'files.json').write_text(json.dumps({str(path): [str(saved[0]), oct(saved[1])] if saved else None
                                                     for path, saved in copies.items()}, indent=2) + '\n')
        print(f'SV1 backup: {backup}', flush=True)
        touched = []
        proxy_reload = False
        try:
            for path, data, mode in changed:
                touched.append(path)
                replace(path, data, mode)
                if path == NGINX:
                    run(NGINX_BIN, '-t')
                    proxy_reload = True
                    run('systemctl', 'reload', 'nginx')
            run(DEST / 'site-check.sh', 'evidence')
            require(snapshot() == before, 'release links or application service invocations changed')
        except BaseException:
            for path in reversed(touched):
                if saved := copies[path]:
                    replace(path, saved[0].read_bytes(), saved[1])
                else:
                    path.unlink(missing_ok=True)
            if proxy_reload:
                run(NGINX_BIN, '-t')
                run('systemctl', 'reload', 'nginx')
            raise
        print('PASS 已更新代理与接收器，发布链接和服务 InvocationID 未变')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument('--check', action='store_true')
    mode.add_argument('--apply', action='store_true')
    try:
        prepare(parser.parse_args().check)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        parser.exit(1, f'SV1 preparation failed: {error}\n')
