/** Compile-time markers for the native article editor. Live Astro never uses these. */
export const editorSlot = (name: string) => `__SLORAY_POST_EDITOR_${name}__`;
export const editorHole = (name: string) => `<!--sl:slot:post-editor-${name}-->`;
export const pageEditorSlot = (name: string) => `__SLORAY_PAGE_EDITOR_${name}__`;
export const pageEditorHole = (name: string) => `<!--sl:slot:page-editor-${name}-->`;
