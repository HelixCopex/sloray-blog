import { createHash } from 'node:crypto';

export interface MermaidMeasurement {
  source: string;
  start: number;
  end: number;
  fingerprint: string;
}

export function mermaidPlaceholders(markdown: string, missing?: MermaidMeasurement[]) {
  return (offset: number | undefined, source: string) => {
    if (offset === undefined) return;
    const newline = markdown.indexOf('\n', offset);
    const line = markdown.slice(offset, newline === -1 ? undefined : newline).trimEnd();
    const opening = /^(?:`{3,}|~{3,})[ \t]*mermaid(?=[ \t]|$)/.exec(line);
    if (!opening) return;
    const attribute = /[ \t]placeholder=([^\s]*)/.exec(line.slice(opening[0].length));
    if (!attribute && !missing) return;

    const fingerprint = createHash('sha256').update(source).digest('hex').slice(0, 16);
    const data = /^([1-9]\d{0,5})x([1-9]\d{0,5}):([a-f0-9]{16})$/.exec(attribute?.[1] ?? '');
    if (data?.[3] === fingerprint) return { width: Number(data[1]), height: Number(data[2]) };

    if (missing) {
      const start = offset + (attribute ? opening[0].length + attribute.index : line.length);
      const end = attribute ? start + attribute[0].length : start;
      missing.push({ source, start, end, fingerprint });
    }
  };
}
