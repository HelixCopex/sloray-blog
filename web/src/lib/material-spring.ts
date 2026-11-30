// Material 3 Standard scheme, md.sys.motion.spring.{default,slow}.spatial.
// https://m3.material.io/styles/motion/overview/specs
const standardSpatial = {
  default: { stiffness: 700, damping: .9 },
  slow: { stiffness: 300, damping: .9 },
};

// Material 3 effects springs are critically damped (1.0).
const effectsCurve = Array.from({ length: 31 }, (_, index) => {
  const scaledTime = index / 3;
  return index === 30 ? 1 : Number((1 - (1 + scaledTime) * Math.exp(-scaledTime)).toFixed(6));
});
export const criticallyDampedEasing = `linear(${effectsCurve.join(',')})`;
function effectsTiming(stiffness: number) {
  return { duration: 10000 / Math.sqrt(stiffness), easing: criticallyDampedEasing, fill: 'both' as const };
}
export const defaultEffectsTiming = effectsTiming(1600);
export const fastEffectsTiming = effectsTiming(3800);

export interface SpatialAnimation {
  animation: Animation;
  velocity: () => number[];
}

export function animateSpatial(
  element: HTMLElement,
  frames: Keyframe[],
  displacement: number[],
  id: string,
  speed: keyof typeof standardSpatial,
  previousVelocity?: number[],
): SpatialAnimation {
  // Project the interrupted spring's velocity onto the new path in layout coordinates.
  const distanceSquared = displacement.reduce((sum, value) => sum + value ** 2, 0);
  const initialVelocity = previousVelocity && distanceSquared > 0
    ? displacement.reduce((sum, value, index) => sum + value * previousVelocity[index], 0) / distanceSquared
    : 0;

  // Solve the underdamped spring equation and sample it for the Web Animations API.
  const { stiffness, damping } = standardSpatial[speed];
  const decay = damping * Math.sqrt(stiffness);
  const frequency = Math.sqrt(stiffness - decay ** 2);
  const sine = (decay - initialVelocity) / frequency;
  const duration = 1000 * Math.log(Math.hypot(1, sine) / .001) / decay;
  const samples = Math.ceil(duration * .12);
  const curve = Array.from({ length: samples + 1 }, (_, index) => {
    if (index === samples) return 1;
    const t = duration * index / (1000 * samples);
    const remaining = Math.exp(-decay * t) * (Math.cos(frequency * t) + sine * Math.sin(frequency * t));
    return Number((1 - remaining).toFixed(6));
  });
  const animation = element.animate(frames, { id, duration, easing: `linear(${curve.join(',')})`, fill: 'both' });
  return { animation, velocity };

  function velocity() {
    const milliseconds = animation.currentTime;
    if (typeof milliseconds !== 'number' || milliseconds >= duration) return displacement.map(() => 0);
    const t = milliseconds / 1000;
    const progressPerSecond = Math.exp(-decay * t) * (initialVelocity * Math.cos(frequency * t)
      + (frequency + decay * sine) * Math.sin(frequency * t));
    return displacement.map(value => value * progressPerSecond);
  }
}
