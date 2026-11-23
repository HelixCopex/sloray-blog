#!/usr/bin/env python3
"""用真实 PG 验证开发数据库的首次初始化、重复启动和重启保留数据。"""
import os
import pathlib
import subprocess
import tempfile
import urllib.parse
from smoke_support import ROOT, port

with tempfile.TemporaryDirectory(prefix="sloray-dev-db-") as directory:
    root = pathlib.Path(directory) / "private database"
    env = os.environ | {"SLORAY_DEV_DB_DIR": str(root), "SLORAY_DEV_DB_PORT": str(port())}

    def control(action, check=True):
        return subprocess.run([str(ROOT / "scripts/dev-db.sh"), action], env=env,
                              check=check, capture_output=True, text=True, timeout=45)

    try:
        status = control("status", check=False)
        assert status.returncode != 0 and "尚未初始化" in status.stderr and not root.exists()
        started = control("start")
        assert not started.stdout and "[INFO] [dev-db.sh] 本地数据库 sloray 就绪" in started.stderr
        first = control("url").stdout.strip()
        parts = urllib.parse.urlsplit(first)
        assert parts.hostname == "127.0.0.1" and parts.path == "/sloray"
        assert parts.port == int(env["SLORAY_DEV_DB_PORT"])
        assert (root.stat().st_mode & 0o777) == 0o700
        assert ((root / "data").stat().st_mode & 0o777) == 0o700
        assert ((root / "password").stat().st_mode & 0o777) == 0o600
        control("start")
        assert first == control("url").stdout.strip(), "重复启动不能更换密码"
        sql_env = env | {"PGHOST": "127.0.0.1", "PGPORT": str(parts.port),
                         "PGUSER": parts.username, "PGPASSWORD": parts.password, "PGDATABASE": "sloray"}

        def sql(statement, database="sloray"):
            return subprocess.run(["psql", "-X", "-d", database, "-v", "ON_ERROR_STOP=1", "-tAc", statement],
                                  env=sql_env, check=True, capture_output=True, text=True).stdout.strip()

        status = control("status")
        assert "PostgreSQL" in status.stdout and "sloray 就绪" in status.stderr
        assert parts.password not in started.stderr + status.stdout + status.stderr
        sql("ALTER DATABASE sloray ALLOW_CONNECTIONS false", "postgres")
        for action in ("status", "start"):
            unavailable = control(action, check=False)
            assert unavailable.returncode != 0
            assert "[ERROR] [dev-db.sh] PostgreSQL 已运行，但无法连接应用库 sloray" in unavailable.stderr
            assert "就绪" not in unavailable.stderr and parts.password not in unavailable.stderr
        sql("ALTER DATABASE sloray ALLOW_CONNECTIONS true", "postgres")
        assert "sloray 就绪" in control("status").stderr
        print("PASS 未初始化、应用库拒绝连接及恢复状态正确，日志级别和输出流可区分且不含密码")
        sql("ALTER DATABASE postgres ALLOW_CONNECTIONS false")
        failed = control("start", check=False)
        assert failed.returncode != 0 and "无法通过维护库 postgres 检查应用库" in failed.stderr
        assert "创建应用库" not in failed.stderr
        sql("ALTER DATABASE postgres ALLOW_CONNECTIONS true")
        print("PASS 维护库查询失败时终止启动检查，保留已有应用库")
        sql("CREATE TABLE dev_marker(value text); INSERT INTO dev_marker VALUES('keep')")
        control("stop")
        status = control("status", check=False)
        assert status.returncode != 0 and "已停止" in status.stderr
        assert control("url", check=False).returncode != 0
        del env["SLORAY_DEV_DB_PORT"]
        control("start")
        assert first == control("url").stdout.strip(), "重启需保留自定义端口和密码"
        assert sql("SELECT value FROM dev_marker") == "keep"
        control("status")
        print("PASS 开发数据库首次初始化、TCP 密码连接、私有权限、重复启动与重启保留数据")
    finally:
        control("stop", check=False)
