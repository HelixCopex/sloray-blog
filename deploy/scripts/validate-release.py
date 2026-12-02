#!/usr/bin/env python3
"""解包前拒绝越界/链接/设备文件，检查发布目录不引用外部路径。"""
import argparse
import pathlib
import re
import tarfile


def archive(path):
    tops=set()
    names=set()
    size=0
    with tarfile.open(path, 'r:gz') as bundle:
        for member in bundle:
            name=pathlib.PurePosixPath(member.name)
            if name.is_absolute() or '..' in name.parts or not name.parts:
                raise ValueError('发布包含越界路径')
            if not (member.isfile() or member.isdir()):
                raise ValueError('发布包不能包含链接、设备或其它特殊文件')
            if member.mode & 0o7000:
                raise ValueError('发布包不能包含特殊权限位')
            if name in names or len(names)>=100_000:
                raise ValueError('发布包的路径重复或文件数量超限')
            names.add(name)
            size+=member.size
            if size>1024**3:
                raise ValueError('发布包解压大小超限')
            tops.add(name.parts[0])
    if len(tops)!=1: raise ValueError('发布包必须只有一个根目录')


def directory(path, sealed=False, installed=False):
    root=pathlib.Path(path).resolve()
    reserved=pathlib.Path('.archive-sha256')
    files=set()
    for file in root.rglob('*'):
        if file.is_symlink() or not (file.is_file() or file.is_dir()):
            raise ValueError('发布目录不能含符号链接或特殊文件')
        required_mode=0o005 if file.is_dir() or file==root/'bin/sloray' else 0o004
        if sealed and not (installed and file==root/reserved) and file.stat().st_mode & required_mode != required_mode:
            raise ValueError(f'服务用户无法读取发布文件：{file.relative_to(root)}')
        if file.is_file():
            files.add(file.relative_to(root))
    checksum=root/'SHA256SUMS'
    if sealed and not checksum.is_file():
        raise ValueError('正式发布包缺少 SHA256SUMS')
    listed=set()
    if checksum.exists():
        for line in checksum.read_text().splitlines():
            match=re.fullmatch(r'[0-9a-fA-F]{64} [ *](.+)',line)
            if not match: raise ValueError('校验清单格式无效')
            name=pathlib.PurePosixPath(match[1])
            if name.is_absolute() or '..' in name.parts:
                raise ValueError('校验清单不能引用发布目录之外的文件')
            if not (root/name).is_file(): raise ValueError('校验清单引用不存在的文件')
            if name in listed:
                raise ValueError('校验清单包含重复路径')
            listed.add(name)
    if sealed:
        if (not installed and reserved in files) or listed!=files-{pathlib.Path('SHA256SUMS'), reserved}:
            raise ValueError('校验清单必须覆盖发布包内全部文件')

if __name__=='__main__':
    parser=argparse.ArgumentParser(); parser.add_argument('--archive'); parser.add_argument('--directory')
    parser.add_argument('--sealed', action='store_true'); parser.add_argument('--installed', action='store_true')
    args=parser.parse_args()
    try:
        if args.archive: archive(args.archive)
        elif args.directory: directory(args.directory, args.sealed, args.installed)
        else: parser.error('需要 archive 或 directory')
    except (ValueError, OSError, tarfile.TarError) as error:
        raise SystemExit(str(error))
