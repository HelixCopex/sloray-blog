# 文内查找与全站检索

Postgres 是文章、独立页面与全文检索的权威源。`SearchIndex` trait 为将来替换实现保留接缝，
当前实现直接查询 PostgreSQL，不引入第二个搜索存储。决策见 ADR-0009 与 ADR-0016。

## Dock 搜索

用搜索框右侧的分段开关切换「全站」和「文内」，也可以用左右方向键切换。文内查找在文章和独立页面可用，匹配标题、摘要与渲染正文中的字面文字，
忽略大小写，可跨连续的行内格式。输入时显示总数并高亮，回车或下方向键跳到下一处，Shift+回车或上方向键返回上一处。
到达首尾后循环，折叠内容在跳转时展开。当前项使用单独高亮，关闭搜索时移除高亮。
输入框旁的清除图标可清空关键词。点击搜索框外部或按 Esc 收起搜索框。
文内查找复用目录的 80ms 失焦与 140ms 聚焦，在两段之间直接定位，保留搜索框焦点和当前地址。

## 当前实现

检索迁移探测已经安装的 `public.jiebacfg`、`public.zhcfg`，并用“分布式博客架构”验证
能生成多个词。探测成功使用数据库扩展；否则自动使用应用 `jieba-rs` + 内置 simple。
应用随程序携带默认词典，无需服务器安装中文 C 扩展或改全局默认检索配置。

`search_settings` 单行记录 engine（database/app）和 regconfig 名称。
文章和页面的标题 A、摘要 B、正文 C 加权合并为 search_vector；两类内容各有部分 GIN 索引。
公开查询只返回已发布且未删除的内容，文章的发布时间还须已到。

数据库模式由触发器分词，应用模式在保存文章或页面的同一事务中写入分词和源文本摘要。
直接 SQL 修改权威文本时触发器使旧分词失效，worker 重新生成，不会继续使用旧结果。
worker 每批分别处理最多 50 篇文章和 50 个页面。升级后已有页面会补建索引，也可用 `sloray rebuild-search` 立即重建。

查询入口 `GET /api/v1/search?q=...&cursor=...&limit=...`。
关键词 1–300 字，默认 20、最多 50 条。数据库 `websearch_to_tsquery` 解析引号短语、
OR 与 -排除；应用模式保留操作符并先分词文本片段，不拼接用户输入到 SQL。
普通 AND 查询不足一页时尝试 OR 扩展，引号、排除词及显式 OR 查询保持原匹配条件。
完整匹配优先，再按 `ts_rank_cd`、时间、UUID 和内容类型降序 keyset。文章用发布时间，页面用更新时间。
结果标明类型和部分匹配，并显示命中词附近的纯文本片段。结果标题与片段中的命中词会高亮。
游标绑定关键词、扩展模式、engine 和 config。旧格式游标或配置变更后，从搜索第一页开始。
这不是跨请求的数据库快照，编辑正文造成 rank 变化时分页结果可能移动。

## 重建与配置切换

```bash
sloray rebuild-search
```

数据库模式用触发器重建文章和页面向量，应用模式清空向量后分批从权威文本生成。
重建可重复执行，不依赖磁盘缓存。更改 search_settings 后必须重建；不要仅修改全局
`default_text_search_config`，所有查询都显式指定配置。

切到已安装扩展前先验证中文分词。维护窗口内更改配置并使旧向量失效：

```sql
BEGIN;
UPDATE search_settings SET engine='database',config='public.jiebacfg' WHERE singleton;
UPDATE posts SET search_source=NULL,search_vector=NULL;
UPDATE pages SET search_source=NULL,search_vector=NULL;
COMMIT;
```

然后执行 rebuild-search；切回应用模式用 `engine='app',config='pg_catalog.simple'`，
同样使旧向量失效并重建。SQL 表名及字段以迁移为准；无需安装独立“sloray-migrate”二进制。

## 可选扩展安装

`deploy/scripts/install-pg-jieba.sh` 按上游 CMake 和递归子模块流程构建。
`PG_CONFIG` 必须指向目标数据库大版本对应的开发工具，安装后显式在应用库创建扩展，
并用 SQL 验证中文词元；安装不是启动前提。

```bash
sudo PG_CONFIG=/usr/lib/postgresql/17/bin/pg_config \
  deploy/scripts/install-pg-jieba.sh
```

`zhparser` 作为已部署环境的另一种配置可被探测；仓库不自动安装或修改词典。
原生扩展的字典路径、服务器 ABI 和运维权限必须在目标宿主验证。
本地无扩展模式、触发器失效与重建、中文匹配、排序/游标和压测由
`scripts/smoke-search.py` 执行，实际测量见 [verification.md](verification.md)。
该脚本和浏览器测试共用 [测试内容](../scripts/search_fixtures.py)，覆盖中英文、数字、短语、代码标识符、混合分页与内容可见性。
设置 `SLORAY_TEST_SEARCH=only` 运行 `scripts/smoke-browser.py` 可验证搜索界面和目录跳转。

## 扩展边界

不做复杂查询语言、自定义词典 UI 或多语言拼写纠错。
若规模证明 PG FTS 的延迟或功能不足，再写 ADR 引入 outbox 到独立索引；
不能同时写两个权威存储。PG trigram 模糊搜索不是当前公开契约。
