import { fromMarkdown } from 'mdast-util-from-markdown';
import { definitions } from 'mdast-util-definitions';
import type { RootContent } from 'mdast';

function escape(value: string) {
  return value.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;').replaceAll('"', '&quot;');
}

function link(href: string | undefined, children: string) {
  if (!href || !/^https?:\/\//i.test(href)) return children;
  try {
    const url = new URL(href);
    if (url.username || url.password) return children;
    return `<a href="${escape(url.href)}" rel="ugc nofollow noreferrer">${children}</a>`;
  } catch { return children; }
}

/** Closed renderer: only these node types can produce markup. No image pipeline runs. */
export function commentMarkdown(source: string): string {
  const tree = fromMarkdown(source);
  const definition = definitions(tree);
  function render(node: RootContent): string {
    const inner = () => 'children' in node ? node.children.map(render).join('') : '';
    switch (node.type) {
      case 'text': return escape(node.value).replaceAll('\n', '<br>');
      case 'html': return escape(node.value);
      case 'break': return '<br>';
      case 'image': case 'imageReference': return escape(node.alt ?? '');
      case 'link': return link(node.url, inner());
      case 'linkReference': return link(definition(node.identifier)?.url, inner());
      case 'paragraph': return `<p>${inner()}</p>`;
      case 'blockquote': return `<blockquote>${inner()}</blockquote>`;
      case 'emphasis': return `<em>${inner()}</em>`;
      case 'strong': return `<strong>${inner()}</strong>`;
      case 'inlineCode': return `<code>${escape(node.value)}</code>`;
      case 'code': {
        const lines = node.value.split(/\r\n?|\n/).map(line => `<span class="line">${escape(line)}</span>`);
        const width = String(lines.length).length;
        return `<pre><code class="numbered-code" style="--line-number-width:${width}ch">${lines.join('\n')}</code></pre>`;
      }
      case 'list': return node.ordered ? `<ol>${inner()}</ol>` : `<ul>${inner()}</ul>`;
      case 'listItem': return `<li>${inner()}</li>`;
      case 'heading': return `<p>${inner()}</p>`;
      default: return '';
    }
  }
  return tree.children.map(render).join('');
}
