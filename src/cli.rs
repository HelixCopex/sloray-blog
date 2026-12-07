use clap::{Parser, Subcommand};
use sloray_setup::systemd;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "sloray", version, about)]
pub(crate) struct Cli {
    /// 运行时配置文件路径（默认 /srv/sloray/shared/config.json）。
    /// 也可以用环境变量 `SLORAY_CONFIG_FILE` 指定。
    #[arg(long, env = "SLORAY_CONFIG_FILE", global = true)]
    pub config: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub(crate) enum Command {
    /// 领取持久化渲染任务，串行驱动独立 Node 子进程。
    RenderWorker {
        /// 处理当前可领取的任务后退出。
        #[arg(long)]
        once: bool,
        /// 首次安装时回填并启用首个渲染版本，不改变已有版本或候选。
        #[arg(long, conflicts_with = "once")]
        bootstrap: bool,
        /// 以 stdin/stdout 单次协议运行，不连接数据库（构建期对照用）。
        #[arg(long, conflicts_with_all = ["once", "bootstrap"])]
        worker: bool,
        /// 打印本构建的原生渲染器指纹后退出。
        #[arg(long, conflicts_with_all = ["once", "bootstrap", "worker"])]
        print_version: bool,
        /// 打印本构建写入成品的读端格式后退出。
        #[arg(long, conflicts_with_all = ["once", "bootstrap", "worker", "print_version"])]
        print_reader_format: bool,
        /// 以 stdin/stdout 协议运行预览与嵌入对照，不连接数据库（构建期对照用）。
        #[arg(
            long,
            conflicts_with_all = ["once", "bootstrap", "worker", "print_version", "print_reader_format"]
        )]
        preview_worker: bool,
        /// 兼容旧发布脚本；原生渲染器忽略此路径。
        #[arg(
            long,
            env = "SLORAY_RENDER_ENTRY",
            default_value_os_t = crate::render::default_entry()
        )]
        entry: PathBuf,
    },
    /// 准备、核查和切换 Markdown 公共成品。
    Render {
        #[command(subcommand)]
        action: RenderAction,
        /// 兼容旧发布脚本；原生渲染器忽略此路径。
        #[arg(
            long,
            global = true,
            env = "SLORAY_RENDER_ENTRY",
            default_value_os_t = crate::render::default_entry()
        )]
        entry: PathBuf,
    },
    /// 后台任务：定时发布与过期状态清理；--once 可用于调度器。
    Worker {
        #[arg(long)]
        once: bool,
    },
    /// 从浏览去重记录与点赞重建计数。
    RebuildStats,
    /// 从文章原文全量重建中文全文检索索引。
    RebuildSearch,
    /// 只读检查配置与数据库是否已完成私有原图桶迁移。
    MediaPreflight,
    /// 列出超过保留期的未登记公开成品；--apply 才执行对象删除。
    MediaGc {
        #[arg(long)]
        apply: bool,
    },
    /// 输出 OpenAPI 契约，无需数据库或运行时配置。
    Openapi,
    /// 启动 HTTP 服务。
    ///
    /// 未配置数据库时**照常启动**并进入 setup 模式，
    /// 打开 `/setup` 用一次性 token 完成初始化。
    Serve {
        /// 显式监听地址，优先于配置文件与 EnvironmentFile（systemd 实例使用）。
        #[arg(long)]
        bind: Option<std::net::SocketAddr>,
    },

    /// 数据库迁移。
    Migrate {
        #[command(subcommand)]
        action: MigrateAction,
    },

    /// 渲染/安装 systemd 单元（`cargo install` 场景下的开机自启）。
    Systemd {
        #[command(subcommand)]
        action: SystemdAction,
    },

    /// 打印当前 setup token；`--rotate` 重新生成一个。
    SetupToken {
        /// 生成新 token（旧的立即失效）
        #[arg(long)]
        rotate: bool,
    },
}

#[derive(Subcommand)]
pub(crate) enum RenderAction {
    /// 登记此构建，无锁定长事务地分批回填已有内容。
    Prepare,
    /// 报告本构建的任务、重试和成功成品数量。
    Status,
    /// 在所有公开文档就绪之后切换。
    Activate,
    /// 检查当前活动渲染器以及全部公开成品是否就绪，不改动状态。
    CheckCoverage,
    /// 停用活动成品，保留数据供恢复。纯原生站点不再提供逐请求渲染。
    Disable,
    /// 检查目标读端支持的成品格式。0 表示只支持旧版原文。
    CheckReader {
        #[arg(long)]
        format: i32,
    },
    /// 输出发布目录清理时需要保留的渲染器指纹。
    Retained,
}

#[derive(Subcommand)]
pub(crate) enum MigrateAction {
    /// 应用待执行迁移（带咨询锁，可安全并发调用）
    Up {
        /// 最多应用几步（默认全部）
        steps: Option<u32>,
    },
    /// 回滚迁移（默认 1 步）
    Down { steps: Option<u32> },
    /// 查看迁移状态
    Status,
    /// 删掉所有表再重建 —— **仅用于本地/测试**
    Fresh,
}

#[derive(Subcommand)]
pub(crate) enum SystemdAction {
    /// 只渲染并打印到 stdout，不写任何文件（先看看要装什么）
    Print {
        /// 运行时共享目录（配置与 setup token 所在处）
        #[arg(long)]
        shared: Option<PathBuf>,
        /// Web 构建目录（web/dist）
        #[arg(long)]
        web_dir: Option<PathBuf>,
    },
    /// 写入单元文件，并按需启用服务
    Install {
        /// 单元文件目录
        #[arg(long, default_value = systemd::DEFAULT_UNIT_DIR)]
        dir: PathBuf,
        #[arg(long)]
        shared: Option<PathBuf>,
        #[arg(long)]
        web_dir: Option<PathBuf>,
        /// 只写文件，不执行 systemctl daemon-reload / enable
        #[arg(long)]
        no_enable: bool,
    },
}
