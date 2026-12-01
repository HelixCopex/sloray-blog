import './image-loader';
import './site-wallpaper';
import './toast-runtime.js';
import './page-motion';
import './markdown-disclosure';
import './fragment-scroll';
import './overlay-scrollbar';

// One delegated listener survives ClientRouter navigation. Dock controls use shared press feedback.
document.addEventListener('pointerdown', event => {
  if (event.button !== 0 || matchMedia('(prefers-reduced-motion: reduce)').matches) return;
  const target = (event.target as Element).closest<HTMLElement>('button:not(:disabled, [aria-disabled="true"]), .button-link, .site-dock nav a');
  if (!target || target.closest('.site-dock')) return;
  target.querySelector('.touch-ripple')?.remove();
  const rect = target.getBoundingClientRect();
  const ripple = document.createElement('span');
  ripple.className = 'touch-ripple';
  const size = Math.max(rect.width, rect.height) * 2;
  ripple.style.width = ripple.style.height = `${size}px`;
  ripple.style.left = `${event.clientX - rect.left - size / 2}px`;
  ripple.style.top = `${event.clientY - rect.top - size / 2}px`;
  target.append(ripple);
  // A motion-preference change can cancel a press before animationend fires.
  const [animation] = ripple.getAnimations();
  const remove = () => ripple.remove();
  if (animation) void animation.finished.then(remove, remove);
  else remove();
});
