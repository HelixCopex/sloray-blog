// This classic script runs inside the diagram's opaque-origin sandbox.
const nonce = document.currentScript.nonce;

async function loadEngine(bytes) {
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
  } finally {
    URL.revokeObjectURL(url);
  }
}

window.addEventListener('message', async (event) => {
  if (event.source !== parent || event.data?.type !== 'draw-mermaid') return;
  const { source, colors } = event.data;
  try {
    await loadEngine(event.data.library);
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
    parent.postMessage({ type: 'mermaid-ready', width, height }, '*');
  } catch {
    parent.postMessage({ type: 'mermaid-error' }, '*');
  }
});
