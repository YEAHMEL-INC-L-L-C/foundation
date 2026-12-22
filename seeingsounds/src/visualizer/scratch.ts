// Reusable off-screen canvases for effects drawn every frame.
export type ScratchCanvas = HTMLCanvasElement | OffscreenCanvas;
export type ScratchContext = CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D;

const kept = new Map<string, ScratchCanvas>();

/** The canvas kept under `key`, sized w x h. Its old contents may still be on it. */
export function scratch(key: string, w: number, h: number): { canvas: ScratchCanvas; ctx: ScratchContext } {
  let canvas = kept.get(key);
  if (!canvas || canvas.width !== w || canvas.height !== h) {
    canvas = typeof OffscreenCanvas !== 'undefined' ? new OffscreenCanvas(w, h) : document.createElement('canvas');
    canvas.width = w;
    canvas.height = h;
    kept.set(key, canvas);
  }
  return { canvas, ctx: canvas.getContext('2d') as ScratchContext };
}
