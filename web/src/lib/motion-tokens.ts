export function motionDuration(style: CSSStyleDeclaration, token: string) {
  const value = style.getPropertyValue(token).trim();
  return parseFloat(value) * (value.endsWith('ms') ? 1 : 1000);
}

export function contentFocusTiming(entering: boolean): KeyframeAnimationOptions {
  const style = getComputedStyle(document.documentElement);
  return {
    duration: motionDuration(style, entering ? '--md-duration-short-4' : '--md-duration-short-2'),
    easing: style.getPropertyValue(entering ? '--md-easing-standard' : '--md-easing-standard-accelerate').trim(),
    fill: 'both',
  };
}

export function contentFocusFrames(element: Element, entering: boolean): Keyframe[] {
  const style = getComputedStyle(element);
  const visible = { opacity: 1, filter: style.filter };
  const blur = style.getPropertyValue('--content-focus-blur').trim();
  const hidden = { opacity: 0, filter: style.filter === 'none' ? `blur(${blur})` : `${style.filter} blur(${blur})` };
  return entering ? [hidden, visible] : [visible, hidden];
}

/** MD3 enter/exit curves, shared by every disclosure and its moving label. */
export function disclosureTiming(element: Element, open: boolean) {
  const style = getComputedStyle(element);
  return {
    duration: motionDuration(style, open ? '--md-duration-medium-3' : '--md-duration-short-4'),
    easing: style.getPropertyValue(open ? '--md-easing-emphasized-decelerate' : '--md-easing-standard').trim(),
  };
}
export type DisclosureTiming = ReturnType<typeof disclosureTiming>;
