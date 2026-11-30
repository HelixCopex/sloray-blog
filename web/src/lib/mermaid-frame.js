// This classic script runs inside the diagram's opaque-origin sandbox.
const nonce = document.currentScript.nonce;
let engine;
let pendingDraw;
let rendering = false;

async function loadEngine(bytes, fontCss) {
  const style = document.createElement('style');
  style.textContent = fontCss;
  document.head.append(style);
  const url = URL.createObjectURL(bytes);
  try {
    await new Promise((resolve, reject) => {
      const script = document.createElement('script');
      script.nonce = nonce;
      script.onload = resolve;
      script.onerror = reject;
      script.src = url;
      document.head.append(script);
    });
    if (typeof globalThis.mermaid?.render !== 'function') throw new Error('Missing Mermaid engine');
  } finally {
    URL.revokeObjectURL(url);
  }
}

async function draw({ source, colors, request }) {
  try {
    if (!engine) throw new Error('Engine not prepared');
    await engine;
    // Mermaid measures label widths as it draws. Resolve the chosen face first.
    await document.fonts.load(`14px ${colors.font || 'system-ui'}`, source).catch(() => {});
    document.documentElement.style.colorScheme = colors.dark ? 'dark' : 'light';
    document.documentElement.style.backgroundColor = 'transparent';
    globalThis.mermaid.initialize({
      startOnLoad: false,
      securityLevel: 'strict',
      suppressErrorRendering: true,
      htmlLabels: false,
      theme: 'base',
      look: 'classic',
      flowchart: { curve: 'basis', padding: 16 },
      sequence: { actorMargin: 40, boxMargin: 16 },
      themeVariables: {
        darkMode: colors.dark,
        primaryColor: colors.container,
        primaryTextColor: colors.onContainer,
        primaryBorderColor: colors.container,
        textColor: colors.text,
        lineColor: colors.primary,
        background: colors.surface,
        secondaryColor: colors.surface,
        tertiaryColor: colors.container,
        edgeLabelBackground: colors.surface,
        actorBkg: colors.container,
        actorTextColor: colors.onContainer,
        actorBorder: colors.container,
        actorLineColor: colors.outline,
        signalColor: colors.primary,
        signalTextColor: colors.text,
        noteBkgColor: colors.container,
        noteTextColor: colors.onContainer,
        noteBorderColor: colors.outline,
        labelBoxBkgColor: colors.container,
        labelBoxBorderColor: colors.container,
        labelTextColor: colors.onContainer,
        fontFamily: colors.font || 'system-ui',
        fontSize: '14px',
      },
    });
    const host = document.getElementById('drawing');
    const { svg } = await globalThis.mermaid.render('diagram', source, host);
    host.innerHTML = svg;
    const drawing = host.querySelector('svg');
    // Mermaid's classic shapes use sharp corners. Match the site's rounded filled surfaces.
    drawing.querySelectorAll('.node rect, rect.actor, rect.note, .labelBox').forEach(rect => {
      rect.setAttribute('rx', '12');
      rect.setAttribute('ry', '12');
    });
    const { width, height } = drawing.viewBox.baseVal;
    if (!(width > 0 && height > 0)) throw new Error('Missing diagram dimensions');
    parent.postMessage({ type: 'mermaid-ready', width, height, request }, '*');
  } catch {
    parent.postMessage({ type: 'mermaid-error', request }, '*');
  }
}

window.addEventListener('message', async event => {
  if (event.source !== parent) return;
  if (event.data?.type === 'preload-mermaid') {
    try {
      engine ??= loadEngine(event.data.library, event.data.fontCss);
      await engine;
      parent.postMessage({ type: 'mermaid-engine-ready' }, '*');
    } catch { parent.postMessage({ type: 'mermaid-engine-error' }, '*'); }
  } else if (event.data?.type === 'draw-mermaid') {
    // Theme changes share the engine and serialize Mermaid's global render state.
    // While one render is in flight, only the latest requested theme needs another draw.
    pendingDraw = event.data;
    if (rendering) return;
    rendering = true;
    try {
      while (pendingDraw) {
        const next = pendingDraw; pendingDraw = undefined;
        await draw(next);
      }
    } finally { rendering = false; }
  }
});
