#!/usr/bin/env python3
"""真实 PG 验证大量标签、稀疏网络、索引选择与搜索相关度。"""
import json
import statistics
import time
from urllib.parse import urlencode

from smoke_support import App, ROOT


def get(app, path, **params):
    status, _, result = app.json(path + '?' + urlencode(params), cookie=False)
    assert status == 200, (status, result)
    return result


def check_index_plan(app):
    sql_dir = ROOT / 'crates/content/src'
    related = ('WITH input(prefix) AS (SELECT lower($1::text)), '
               + (sql_dir / 'tag_matches.sql').read_text()
               + (sql_dir / 'related_tags.sql').read_text())
    plan = app.sql(f"""PREPARE recommendations AS {related};
        EXPLAIN (ANALYZE, FORMAT JSON) EXECUTE recommendations('A00097','[]')""")
    parsed = json.loads(plan[plan.index('['):])[0]
    indexes = set()

    def visit(node):
        if 'Index Name' in node:
            indexes.add(node['Index Name'])
        for child in node.get('Plans', []):
            visit(child)

    visit(parsed['Plan'])
    assert {'tags_name_prefix_idx', 'tags_link_prefix_idx'} <= indexes, indexes
    return parsed['Execution Time']


with App() as app:
    network_path = '/api/v1/tags/network'
    search_path = '/api/v1/search'
    assert get(app, network_path) == {'groups': [], 'nodes': [], 'edges': [], 'total_tags': 0}
    # Identical usage counts with lexically distant neighbours. Truncating the
    # alphabet before calculating relations would show 18 unrelated A nodes.
    app.sql("""
        INSERT INTO tags(id,slug,name)
        SELECT gen_random_uuid(), label, label FROM (
            SELECT prefix || lpad(n::text, 5, '0') AS label
            FROM generate_series(1,2048) n CROSS JOIN (VALUES ('A'), ('Z')) sides(prefix)
        ) t;
        INSERT INTO posts(id,slug,title,body_md,status,published_at,author_id)
        SELECT gen_random_uuid(),'pair-' || lpad(n::text,5,'0'),'实地记录','现场笔记',
               'published',now(),(SELECT id FROM users LIMIT 1)
        FROM generate_series(1,2048) n;
        INSERT INTO post_tags(post_id,tag_id)
        SELECT p.id,t.id FROM posts p
        CROSS JOIN (VALUES ('A'), ('Z')) sides(prefix)
        JOIN tags t ON true
        WHERE t.slug = prefix || right(p.slug,5);
        ANALYZE tags; ANALYZE posts; ANALYZE post_tags;
    """)
    start = time.perf_counter()
    graph = get(app, network_path)
    network_ms = (time.perf_counter() - start) * 1000
    names = {node['id']: node['name'] for node in graph['nodes']}
    assert graph['total_tags'] == 4096 and len(names) == 18, graph
    assert len(graph['edges']) == len(graph['groups']) == 9, graph
    assert all(len(g['tag_ids']) == 2 for g in graph['groups'])
    for edge in graph['edges']:
        a, b = sorted([names[edge['source']], names[edge['target']]])
        assert a.startswith('A') and b == 'Z' + a[1:]
        assert edge['shared_posts'] == 1 and edge['affinity'] == 0.5
    assert get(app, network_path) == graph
    print(f'PASS 4096 个公开标签 / 2048 对分离标签，网络稳定保留 18 个节点和 9 条真实连线（HTTP {network_ms:.2f} ms）')

    def search(term, **params):
        return get(app, search_path, q=term, **params)

    plan_time = check_index_plan(app)
    timings = []
    for _ in range(25):
        start = time.perf_counter()
        result = search('a00097')
        timings.append((time.perf_counter() - start) * 1000)
    assert [h['slug'] for h in result['items']] == ['pair-00097']
    assert result['items'][0]['match_reason'] == 'tag'
    assert [(t['name'], t['match_reason'], t['via']) for t in result['related_tags']] == [
        ('A00097', 'exact', None), ('Z00097', 'cooccurrence', 'A00097')]
    print(f'PASS 4096 标签选择性查询，EXPLAIN ANALYZE 命中名称和链接名前缀索引（{plan_time:.2f} ms），'
          f'25 次 HTTP 检索中位 {statistics.median(timings):.2f} ms，P95 {sorted(timings)[23]:.2f} ms')

    # Unfiltered prefix yields more hits than the home network and tag suggestion limits.
    seen, scores, cursor = set(), [], None
    while True:
        page = search('A000', limit=17, **({'cursor': cursor} if cursor else {}))
        assert len(page['related_tags']) <= 12
        assert all(h['id'] not in seen for h in page['items'])
        seen.update(h['id'] for h in page['items'])
        scores.extend(h['relevance'] for h in page['items'])
        cursor = page['next_cursor']
        if not cursor:
            break
    assert len(seen) == 99
    assert scores == sorted(scores, reverse=True) and all(10 <= s < 55 for s in scores)

    # A current alias and its display name both match; the network only counts public co-occurrences.
    tag_id = result['related_tags'][0]['id']
    status, _, saved = app.json('/api/v1/admin/tags/' + tag_id, 'PUT', {
        'slug': 'low-tide', 'previous_slug': 'A00097'})
    assert status == 200, (status, saved)
    assert search('LOW-TIDE')['related_tags'][0]['slug'] == 'low-tide'
    assert search('a00097')['related_tags'][0]['slug'] == 'low-tide'
    for state, post_slug in [('published', 'mixed'), ('draft', 'unlisted'), ('scheduled', 'later'),
                             ('published', 'removed')]:
        post = dict(slug=post_slug, title='潮线实录 low-tide', body_md='采样',
                    status=state, tags=['A00097', '岸线' if post_slug == 'mixed' else '私密线索'])
        if state == 'scheduled':
            post['published_at'] = '2099-01-01T00:00:00Z'
        status, _, saved = app.json('/api/v1/admin/posts', 'POST', post)
        assert status == 201, (status, saved)
        if post_slug == 'removed':
            assert app.json('/api/v1/admin/posts/' + saved['id'], 'DELETE', {'version': 1})[0] == 204
    result = search('low-tide')
    assert [(h['slug'], h['match_reason']) for h in result['items']] == [
        ('mixed', 'text_and_tag'), ('pair-00097', 'tag')], result
    assert result['items'][0]['relevance'] >= result['items'][1]['relevance'] >= 55
    related = result['related_tags']
    assert related[0]['post_count'] == 2
    assert '私密线索' not in [t['name'] for t in related]
    assert [t['relevance'] for t in related] == sorted([t['relevance'] for t in related], reverse=True)
    article_tags = search('采样')['related_tags']
    assert article_tags and all(t['match_reason'] == 'article' for t in article_tags)
    assert not search('私密线索')['related_tags'] and not search('私密线索')['items']
    for q in ['采样 -潮线', '"采样"', '采样 OR 潮线']:
        assert not search(q)['related_tags']
    assert not search('采样 -潮线')['items']
    print('PASS 大前缀结果无重复分页、单调分值、名称和自定义链接、正文加标签提权、隐藏与撤回、操作符范围')

    article = dict(slug='shared-again', title='观测复核', body_md='河岸日志',
                   status='published', tags=['A00097', 'Z00097'])
    assert app.json('/api/v1/admin/posts', 'POST', article)[0] == 201
    graph = get(app, network_path)
    assert graph['total_tags'] == 4097  # 岸线 is new. 私密线索 has no public posts.
    names = {node['id']: node['name'] for node in graph['nodes']}
    weights = {frozenset((names[e['source']], names[e['target']])): e for e in graph['edges']}
    strong = weights[frozenset(('A00097', 'Z00097'))]
    assert strong['shared_posts'] == 2 and abs(strong['affinity'] - 4 / 9) < 1e-9
    suggestions = {t['name']: t for t in search('low-tide')['related_tags']}
    assert suggestions['Z00097']['relevance'] == 67 > suggestions['岸线']['relevance'] == 59
    print('PASS 重复共现的 Jaccard 加权同时决定连线强度及邻居标签的搜索排序')

    for slug, title in [('blue-heading', '雨后的蓝晒曝光实验'), ('blue-tag', '工作记录')]:
        article = dict(slug=slug, title=title, body_md='工作室日志', status='published', tags=['蓝晒'])
        assert app.json('/api/v1/admin/posts', 'POST', article)[0] == 201
    title_hit, tag_hit = search('蓝晒')['items']
    assert (title_hit['slug'], title_hit['match_reason']) == ('blue-heading', 'text_and_tag')
    assert (tag_hit['slug'], tag_hit['match_reason']) == ('blue-tag', 'tag')
    assert title_hit['relevance'] > tag_hit['relevance']
    print('PASS 分词边界差异：标题字面包含「蓝晒」的文章排在仅命中标签的文章之前')

    # Older imports can carry display names that were never URL slugs.
    app.sql("UPDATE tags SET name='胶片 摄影' WHERE slug='A00101'")
    app.sql("UPDATE tags SET name='C++' WHERE slug='Z00102'")
    for term, name, slug, reason in [
        (' 胶片 摄影 ', '胶片 摄影', 'A00101', 'exact'),
        ('胶片 摄', '胶片 摄影', 'A00101', 'prefix'),
        ('c++', 'C++', 'Z00102', 'exact'),
        ('c+', 'C++', 'Z00102', 'prefix'),
    ]:
        result = search(term)
        entry = result['related_tags'][0]
        assert (entry['name'], entry['slug'], entry['match_reason']) == (name, slug, reason)
        assert any(hit['slug'] == 'pair-' + slug[1:] for hit in result['items'])
    print('PASS 历史独立展示名「胶片 摄影」与「C++」支持空格、标点、大小写及前缀检索')


with App() as app:
    # Equal-size and dense topics exercise the sampling boundary without changing the search fixture.
    def publish(slug, tags, status='published'):
        data = dict(slug=slug, title=slug, body_md='记录', status=status, tags=tags)
        code, _, saved = app.json('/api/v1/admin/posts', 'POST', data)
        assert code == 201, (code, saved)

    dense = [f'密集{i:02}' for i in range(20)]
    for i in range(3):
        publish(f'dense-{i}', dense[i:] + dense[:i])
    graph = get(app, network_path)
    assert len(graph['groups']) == 1 and len(graph['groups'][0]['tag_ids']) == 18
    assert len(graph['edges']) == 153  # Every pair of displayed nodes appears in all three posts.
    assert all(e['shared_posts'] == 3 and e['affinity'] == .75 for e in graph['edges'])
    print('PASS 单组 20 标签的三篇文章保留 18 个首页成员，以及成员间全部 153 条真实共现')

    photo = ['显影', '相纸', '底片', '暗房']
    audio = ['波形', '采样', '录音']
    walk = ['路线', '地图']
    for topic, labels, repeats in [('photo', photo, 6), ('audio', audio, 5), ('walk', walk, 1)]:
        for i in range(repeats):
            publish(f'{topic}-{i}', labels)
    publish('weak-bridge', ['暗房', '采样'])
    publish('alone', ['独立'])
    publish('draft-bridge', ['地图', '暗房', '隐藏主题'], 'draft')
    graph = get(app, network_path)
    assert graph == get(app, network_path)
    names = {n['id']: n['name'] for n in graph['nodes']}
    groups = [[names[tag] for tag in g['tag_ids']] for g in graph['groups']]
    assert len(names) == 18 and graph['total_tags'] == 30
    assert len(groups) == 4
    assert set(groups[0]) == set(photo) and set(groups[1]) == set(audio)
    assert len(groups[2]) == 8 and set(groups[2]) <= set(dense)
    assert set(groups[3]) == set(walk)
    grouped = [tag for members in groups for tag in members]
    assert len(grouped) == len(set(grouped)) and set(names.values()) - set(grouped) == {'独立'}
    weights = {frozenset((names[e['source']], names[e['target']])): e for e in graph['edges']}
    assert weights[frozenset(('暗房', '采样'))]['shared_posts'] == 1
    assert frozenset(('地图', '暗房')) not in weights
    assert all(frozenset(members[:2]) in weights for members in groups)
    print('PASS 热门群与小群轮流获得席位；弱桥保留真实连线、主题独立；孤立标签单列、草稿不参与分组')

    for i in range(20):
        publish(f'solo-{i}', [f'单篇{i:02}'])
    app.sql("UPDATE posts SET deleted_at=now() WHERE slug NOT LIKE 'solo-%'")
    graph = get(app, network_path)
    assert len(graph['nodes']) == 18 and graph['total_tags'] == 20
    assert graph['groups'] == graph['edges'] == []
    print('PASS 全部文章只有单个标签时保留独立入口，撤回文章后的主题组自动消失')

    for pair, repeats in [('AB', 6), ('BC', 3), ('CD', 1)]:
        for i in range(repeats):
            publish(f'chain-{pair}-{i}', list(pair))
    graph = get(app, network_path)
    names = {n['id']: n['name'] for n in graph['nodes']}
    assert len(graph['groups']) == 1
    members = [names[tag] for tag in graph['groups'][0]['tag_ids']]
    assert members == list('ABCD'), members
    pairs = {frozenset((names[e['source']], names[e['target']])) for e in graph['edges']}
    assert pairs == {frozenset('AB'), frozenset('BC'), frozenset('CD')}
    print('PASS A—B—C—D 多跳主题保留两个间接成员，与代表词没有共同文章的成员不会增加虚构连线')

    app.sql("UPDATE posts SET deleted_at=now() WHERE deleted_at IS NULL")
    for subject in ['砖石', '录音', '导航']:
        for i in range(6):
            tags = [subject + '甲', subject + '乙', '手记']
            if subject == '录音' and i == 0:
                tags.append('砖石乙')
            publish(subject + str(i), tags)
    graph = get(app, network_path)
    names = {n['id']: n['name'] for n in graph['nodes']}
    groups = [[names[tag] for tag in g['tag_ids']] for g in graph['groups']]
    assert len(groups) == 3 and sum(map(len, groups)) == len(names) == 7
    for subject in ['砖石', '录音', '导航']:
        assert any(set(group[:2]) == {subject + '甲', subject + '乙'} for group in groups)
    edges = {(names[e['source']], names[e['target']]) for e in graph['edges']}
    assert sum('手记' in pair for pair in edges) == 6
    assert any(set(group) == {'砖石甲', '砖石乙', '手记'} for group in groups)
    print('PASS 全部 18 篇共用标签并一次跨主题标注，三个主题仍然分开，六条共用标签连线完整')
