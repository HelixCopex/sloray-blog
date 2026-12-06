#!/usr/bin/env python3
"""Require an exact, fully checked and tagged commit before sealing or deploying."""
import json
import os
from pathlib import Path
import re
import sys
import tomllib
from urllib.parse import urlencode
from urllib.request import Request, urlopen

CI_PATH = ".github/workflows/ci.yml"
REPOSITORY = "HelixCopex/sloray-blog"
CHECKS = {
    "线性历史（禁止 merge commit）",
    "Rust（fmt / clippy / test）",
    "迁移（Postgres 18 上 up / down / up）",
    "Astro（check / build）",
    "治理门禁（行数上限 / 依赖许可证）",
    "部署脚本（语法 / 切换 / 回滚 / Nginx）",
    "物理备份与按时间点恢复",
    "最低 Rust 版本（1.94.1）",
}
PACKAGE = "构建 Debian 发布包"
SEAL = "验证并签署发布包"


def require(condition, message):
    if not condition:
        raise ValueError(message)


class GitHub:
    def __init__(self, token):
        self.token = token

    def get(self, path, **params):
        query = "?" + urlencode(params) if params else ""
        request = Request(
            f"https://api.github.com/repos/{REPOSITORY}{path}{query}",
            headers={"Authorization": f"Bearer {self.token}",
                     "Accept": "application/vnd.github+json",
                     "X-GitHub-Api-Version": "2022-11-28"},
        )
        with urlopen(request, timeout=25) as response:
            return json.load(response)


def matches(run, repo_id, workflow_id, branch, sha):
    return (
        run["workflow_id"] == workflow_id and run["path"].split("@", 1)[0] == CI_PATH
        and run["event"] == "push" and run["head_branch"] == branch and run["head_sha"] == sha
        and run["repository"]["id"] == repo_id
        and (run.get("head_repository") or {}).get("id") == repo_id
    )


def checked(api, run_id, expected):
    jobs = api.get(f"/actions/runs/{run_id}/jobs", filter="latest", per_page=100)["jobs"]
    return all(
        [job["conclusion"] for job in jobs if job["name"] == name] == ["success"]
        for name in expected
    )


def layout_version():
    with Path("Cargo.toml").open("rb") as file:
        version = tomllib.load(file)["workspace"]["package"]["version"]
    require(re.fullmatch(r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)", version), "正式版本须为 X.Y.Z")
    return f"v{version}"


def verify_ref(api, sha, version):
    require(api.get("/git/ref/heads/main")["object"]["sha"] == sha, "main 已推进，本次发布过期")
    tag = api.get(f"/git/ref/tags/{version}")["object"]
    require(tag["type"] == "tag", "需要与 main 一起推送的注解版本标签")
    target = api.get(f"/git/tags/{tag['sha']}")["object"]
    require(target["type"] == "commit" and target["sha"] == sha, "版本标签未指向发布提交")


def artifact(api, run, name):
    candidates = [item["id"] for item in api.get(
        f"/actions/runs/{run}/artifacts", name=name, per_page=100,
    )["artifacts"] if item["name"] == name and not item["expired"]]
    require(len(candidates) == 1, f"找不到唯一有效的发布制品：{name}。如已过期，请重跑完整 main CI。")
    return candidates[0]


def release(api, mode, repo_id, sha, run_id, attempt, version):
    require(re.fullmatch(r"[a-f0-9]{40}", sha), "无效的发布提交")
    verify_ref(api, sha, version)
    workflow = api.get("/actions/workflows/ci.yml")["id"]
    run = api.get(f"/actions/runs/{run_id}")
    require(matches(run, repo_id, workflow, "main", sha), "发布工作流的仓库、事件或提交不匹配")
    require(run["run_attempt"] == attempt, "此工作流已发起更新的执行")
    # Both modes verify the jobs themselves. Seal previously trusted its own
    # `needs:` list to imply they had passed, so adding a check to CHECKS without
    # adding it to `needs` would have signed an unverified package.
    #
    # Seal runs *inside* the workflow it validates, so the run is still in
    # progress and `SEAL` itself has no conclusion yet: it checks only the jobs
    # that must already be green. Deploy runs after the whole workflow finished
    # and therefore also requires the run itself to be completed and successful.
    if mode == "deploy":
        require(run["status"] == "completed" and run["conclusion"] == "success",
                "main 的完整 CI 尚未成功")
        require(checked(api, run_id, CHECKS | {PACKAGE, SEAL}), "main 的完整 CI 尚未成功")
    else:
        require(checked(api, run_id, CHECKS | {PACKAGE}), "main 的完整 CI 尚未成功")
    result = {"version": version, "commit": sha}
    result["archive_id"] = artifact(api, run_id, f"sloray-package-{sha}")
    if mode == "deploy":
        result["bundle_id"] = artifact(api, run_id, f"sloray-provenance-{sha}")
    return result


def main():
    mode = sys.argv[1]
    require(mode in ("seal", "deploy") and os.environ["GITHUB_REPOSITORY"] == REPOSITORY,
            "仅本仓库的正式发布可调用")
    result = release(
        GitHub(os.environ["GH_TOKEN"]), mode, int(os.environ["GITHUB_REPOSITORY_ID"]),
        os.environ["RELEASE_COMMIT"], int(os.environ["RELEASE_CI_RUN"]),
        int(os.environ["RELEASE_CI_ATTEMPT"]), layout_version(),
    )
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
        for key, value in result.items():
            print(f"{key}={value}", file=output)
    print(json.dumps(result, ensure_ascii=False))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError) as error:
        raise SystemExit(str(error)) from error
