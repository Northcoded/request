/** A film's own colour, as an OKLCH lightness, strength and hue. Light enough to read on a dark page. */
export type Colour = { l: number; s: number; h: number };
// Warm white, for pictures with no colour of their own.
export const plain: Colour = { l: 0.88, s: 0.035, h: 80 };

const line = (v: number) => (v /= 255) <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;

/** Finds the hue most of the picture's colour belongs to. `px` is RGBA, a small copy is enough. */
export function colourOf(px: Uint8ClampedArray): Colour {
  const bins = Array.from({ length: 24 }, () => ({ weight: 0, a: 0, b: 0 }));
  let seen = 0;
  for (let n = 0; n < px.length; n += 4) {
    const r = line(px[n]), g = line(px[n + 1]), b = line(px[n + 2]);
    const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
    const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
    const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
    const light = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
    const A = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
    const B = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
    if (light < 0.18 || light > 0.97) continue;
    seen++;
    const chroma = Math.hypot(A, B), weight = chroma ** 1.5 * light;
    const bin = bins[Math.floor((Math.atan2(B, A) / Math.PI + 1) * 11.999)];
    bin.weight += weight;
    bin.a += A * weight;
    bin.b += B * weight;
  }
  if (!seen) return plain;
  // A colour can sit on the edge between two bins, so neighbours count together.
  const near = (n: number) => [bins[(n + 23) % 24], bins[n], bins[(n + 1) % 24]];
  let best = near(0), most = 0;
  for (let n = 0; n < 24; n++) {
    const trio = near(n), weight = trio.reduce((w, x) => w + x.weight, 0);
    if (weight > most) { most = weight; best = trio; }
  }
  const a = best.reduce((v, x) => v + x.a, 0) / most, b = best.reduce((v, x) => v + x.b, 0) / most;
  const chroma = Math.hypot(a, b);
  if (!most || chroma < 0.01) return plain;
  const h = (Math.atan2(b, a) * 180 / Math.PI + 360) % 360;
  // Reds turn pink when they are this light, so they stay a little deeper.
  const red = h < 48 || h > 345;
  return { l: red ? 0.77 : 0.85, s: Math.min(red ? 0.145 : 0.115, Math.max(0.085, chroma * 1.15)), h: Math.round(h) };
}
