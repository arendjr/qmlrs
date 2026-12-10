// Shared palette and wave curve, imported by toolbox.js.
// Standard ES module exports: only these names are visible to importers.

export const palette = ["#79a8ff", "#3ddc97", "#ffcf70", "#d58cff"];

export function wave(seed) {
    return 0.5 + 0.5 * Math.sin(seed * 0.7);
}
