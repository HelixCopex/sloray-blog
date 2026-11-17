export function motionDuration(style: CSSStyleDeclaration, token: string) {
  const value = style.getPropertyValue(token).trim();
  return parseFloat(value) * (value.endsWith('ms') ? 1 : 1000);
}

/** MD3 enter/exit curves, shared by every disclosure and its moving label. */
export function disclosureTiming(element: Element, open: boolean) {
  const style = getComputedStyle(element);
  return {
    duration: motionDuration(style, open ? '--md-duration-medium-3' : '--md-duration-short-4'),
    easing: style.getPropertyValue(open ? '--md-easing-emphasized-decelerate' : '--md-easing-emphasized-accelerate').trim(),
  };
}
export type DisclosureTiming = ReturnType<typeof disclosureTiming>;
