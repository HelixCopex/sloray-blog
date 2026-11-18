import type { Revision } from './api';
import { lineDiff } from './revision-diff';

export function revisionView(revision: Revision, older?: Revision) {
  const body = older ? lineDiff(older.body_md, revision.body_md) : undefined;
  const counts = body?.tooLarge ? undefined : body;
  const unavailable = older ? '差异过大' : '无对比版本';
  return {
    time: new Date(revision.created_at).toLocaleString('zh-CN', {timeZone:'Asia/Shanghai'}),
    titleChanged: !!older && older.title !== revision.title,
    olderTitle: older?.title,
    body,
    counts,
    summary: counts ? `正文新增 ${counts.added} 行，删除 ${counts.removed} 行` : unavailable,
    message: !older ? '无更早版本可比较' : older.title === revision.title && older.body_md === revision.body_md ? '标题与正文无变化' : '',
  };
}
