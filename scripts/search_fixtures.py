"""Public and hidden search fixtures for isolated smoke databases."""


def seed_search_content(app):
    spacing = ('记录沿河步道的环境音，并检查测量仪器的时间戳。' * 12 + '\n\n') * 10
    articles = [
        dict(slug='search-acoustics', title='河岸声学记录', summary='一组现场录音。', status='published',
             tags=['水听器', '声景', '水声观测', '谱图', '采样器'], body_md=(
            '## 桥下\n\n回**声**来自桥洞。\n\n' + spacing
            + '## 下游\n\nRust 工具记录潮汐，并分析 signal processing。这里还有回声。\n\n'
            + '<details>\n<summary>录音附记</summary>\n\n最后一处回声较短。\n\n</details>\n'
        )),
        dict(slug='search-runtime', title='Rust Rust Rust 运行时笔记', status='published',
             body_md='异步调度、事件循环与 `poll_ready`。', tags=['声景']),
        dict(slug='search-scheduled', title='潮汐 测试预约文章', status='scheduled',
             published_at='2099-01-01T00:00:00Z', body_md='未来文章，Rust。', tags=['水听器', '未公开样签']),
    ]
    pages = [
        dict(slug='search-tide-handbook', title='潮汐观测手册', summary='OpenTelemetry 采样指南。',
             body_md='无需提交的校准说明，2026 年采用 `tokio::spawn`。\n\n```text\n'
                     + 'channel_sample ' * 15 + 'spectral_tail\n```', status='published'),
        dict(slug='search-glossary', title='声学术语页', summary='术语索引。',
             body_md='## 术语\n\n光谱标定与 `waveform` 示例。', status='published'),
        dict(slug='search-unlisted-draft', title='潮汐测试草稿', body_md='Rust 测试草稿。', status='draft'),
        dict(slug='search-obsolete', title='潮汐废弃手册', body_md='废弃内容。', status='published'),
    ]
    for article in articles:
        status, _, result = app.json('/api/v1/admin/posts', 'POST', article)
        assert status == 201, (status, result)
    for page in pages:
        status, _, result = app.json('/api/v1/admin/pages', 'POST', page | {'show_in_nav': False, 'nav_order': 0})
        assert status == 201, (status, result)
        if page['slug'] == 'search-obsolete':
            assert app.json(f"/api/v1/admin/pages/{result['id']}", 'DELETE', {'version': result['version']})[0] == 204
