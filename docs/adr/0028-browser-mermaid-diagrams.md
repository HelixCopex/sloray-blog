# ADR-0028: Isolate Mermaid rendering in the reader

**Status:** Accepted (source code display method superseded by ADR-0038)
**Date:** 2026-11-15

Posts, standalone pages, and the admin editor need to display diagrams that authors draw inside Markdown fences. Diagrams can contain unpublished draft text. Public pages depend on a cacheable SSR body, and the admin preview reuses the same sanitized result. Readers on narrow screens also need to read the nodes clearly.

1. `body_md` in Postgres stores the Mermaid source. The shared Markdown pipeline only wraps the sanitized `language-mermaid` code block in a native source collapsible region. The code is readable in the first response. After a successful render it is collapsed by default. On syntax errors or when scripts are disabled, the source remains readable and copyable.
2. The browser loads the official `@mermaid-js/tiny` diagram engine distributed with the site when a diagram approaches the viewport. Tiny uses Dagre layout and supports common diagram types such as flowcharts and sequence diagrams. It omits mindmap, architecture, KaTeX, and the ELK engine that ships with the full package, reducing the download and execution cost of each first render.
3. Each diagram renders inside a separate sandboxed iframe with `allow-scripts`, without granting same-origin permission. The page reads the engine once from a same-origin address and passes the engine file and the diagram source separately to the sandbox over messages. Mermaid runs in strict mode. The frame's CSP allows only scripts provided by the app and restricts forms, connections, and external content. The body, drafts, and author-provided SVG/CSS do not need to be sent to a third-party service.
4. Diagrams use the current theme's surface, outline, and text colors. Wide diagrams scroll within their own area, and the SVG keeps the author-provided `accTitle` / `accDescr`. Leaving the page or replacing the preview releases the old render instance.

When upgrading, pin the actual published package through the lockfile and regression-test rendered diagrams, source fallback, page switching, and light and dark themes on public pages and in the admin preview. The build package retains the original Mermaid script and the MIT license. Third-party attribution text that ships with the package is placed at `/licenses/mermaid-third-party.txt` on the site. After you roll back the binary and the web build, saved Mermaid fences remain readable as ordinary Markdown code blocks.

[Mermaid syntax on GitHub](https://docs.github.com/en/get-started/writing-on-github/working-with-advanced-formatting/creating-diagrams) and [Mermaid official Tiny build documentation](https://mermaid.js.org/config/usage.html#tiny-mermaid).
