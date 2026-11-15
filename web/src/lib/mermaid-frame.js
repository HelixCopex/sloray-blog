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
    document.documentElement.style.backgroundColor = colors.surface;
    globalThis.mermaid.initialize({
      startOnLoad: false,
      securityLevel: 'strict',
      suppressErrorRendering: true,
      htmlLabels: false,
      theme: 'base',
      themeVariables: {
        darkMode: colors.dark,
        primaryColor: colors.container,
        primaryTextColor: colors.text,
        primaryBorderColor: colors.outline,
        textColor: colors.text,
        lineColor: colors.text,
        background: colors.surface,
        secondaryColor: colors.surface,
        tertiaryColor: colors.container,
        edgeLabelBackground: colors.surface,
        actorBkg: colors.container,
        actorTextColor: colors.text,
        actorBorder: colors.outline,
        actorLineColor: colors.outline,
        signalColor: colors.text,
        signalTextColor: colors.text,
        noteBkgColor: colors.container,
        noteTextColor: colors.text,
        fontFamily: 'system-ui, sans-serif',
      },
    });
    const host = document.getElementById('drawing');
    const { svg } = await globalThis.mermaid.render('diagram', source, host);
    host.innerHTML = svg;
    const drawing = host.querySelector('svg');
    const { width, height } = drawing.viewBox.baseVal;
    if (!(width > 0 && height > 0)) throw new Error('Missing diagram dimensions');
    parent.postMessage({ type: 'mermaid-ready', width, height }, '*');
  } catch {
    parent.postMessage({ type: 'mermaid-error' }, '*');
  }
});
