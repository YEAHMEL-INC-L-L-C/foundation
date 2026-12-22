export type RGB = [number, number, number];

export const rgba = ([r, g, b]: RGB, a: number) =>
  `rgba(${Math.round(r)}, ${Math.round(g)}, ${Math.round(b)}, ${Math.max(0, Math.min(1, a)).toFixed(3)})`;

export const mixRgb = (a: RGB, b: RGB, f: number): RGB => [
  a[0] + (b[0] - a[0]) * f,
  a[1] + (b[1] - a[1]) * f,
  a[2] + (b[2] - a[2]) * f,
];

/** The colour, lifted towards white where it is too dark to read on the black stage. */
export function readable(c: RGB): RGB {
  const light = (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]) / 255;
  return light >= 0.4 ? c : mixRgb(c, [255, 255, 255], (0.4 - light) / (1 - light));
}
