import type { components } from './schema';
type ThemePackage = components['schemas']['ThemePackage'];
export const defaultTheme: ThemePackage;
export function cssForStyle(css: string): string;
export function themeCss(theme: ThemePackage): string;
export function footerUrl(value: string): string | undefined;
export function footerContent(theme: ThemePackage, siteName: string): { text: string; links: { label: string; href: string }[] };
export function socialLinks(theme: ThemePackage): { platform: string; label: string; href: string; mark: string }[];
export function socialLabel(platform: string): string | undefined;
export function escapeHtml(value: unknown): string;
export function previewHtml(theme: ThemePackage, styles: string, appearance?: string, icons?: string, origin?: string): string;
export const defaultBackground: import('./schema').components['schemas']['ThemeBackground'];
export function safeImageUrl(value?: string | null): string;
export function backgroundCss(background?: import('./schema').components['schemas']['ThemeBackground'] | null): string;

export const widgetLabels: Record<string, string>;
export const widgetIcons: Record<string, string>;
export function homeRows(theme: ThemePackage): (import('./schema').components['schemas']['HomeRow'] & { widgets: import('./schema').components['schemas']['HomeWidget'][] })[];
