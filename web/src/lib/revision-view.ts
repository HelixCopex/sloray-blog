import type { Revision } from './api';
import { lineDiff } from './revision-diff';

export function revisionView(revision: Revision, older?: Revision) {
  const body = older ? lineDiff(older.body_md, revision.body_md) : undefined;
  return {
    time: new Date(revision.created_at).toLocaleString('zh-CN', {timeZone:'Asia/Shanghai'}),
    titleChanged: !!older && older.title !== revision.title,
    olderTitle: older?.title,
    body,
    message: !older ? '无更早版本可比较' : older.title === revision.title && older.body_md === revision.body_md ? '标题与正文无变化' : '',
  };
}
