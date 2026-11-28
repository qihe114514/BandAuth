type RGB = [number, number, number];

function rgb(hex: string): RGB {
  return [1, 3, 5].map((start) => parseInt(hex.slice(start, start + 2), 16) / 255) as RGB;
}

function linear(channel: number) {
  return channel <= 0.04045 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
}

function luminance([red, green, blue]: RGB) {
  return 0.2126 * linear(red) + 0.7152 * linear(green) + 0.0722 * linear(blue);
}

export function contrastRatio(foreground: string, background: string) {
  const a = luminance(rgb(foreground)), b = luminance(rgb(background));
  return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
}

export function hueOf(hex: string) {
  const [r, g, b] = rgb(hex);
  const max = Math.max(r, g, b);
  const chroma = max - Math.min(r, g, b);
  if (!chroma) return 0;
  const sector = max === r ? (g - b) / chroma : max === g ? 2 + (b - r) / chroma : 4 + (r - g) / chroma;
  return (sector * 60 + 360) % 360;
}

export function contrastContours(hue: number, reference: string, ratio: number) {
  const referenceLuminance = luminance(rgb(reference));
  const darkLimit = (referenceLuminance + 0.05) / ratio - 0.05;
  const lightLimit = (referenceLuminance + 0.05) * ratio - 0.05;
  const hueChannels = [5, 3, 1].map((offset) => {
    const k = (offset + hue / 60) % 6;
    return Math.max(0, Math.min(k, 4 - k, 1));
  });

  // At a fixed hue and saturation, each sRGB channel grows linearly with HSV brightness.
  function brightness(limit: number, channels: number[]) {
    let low = 0, high = 1;
    for (let step = 0; step < 16; step++) {
      const value = (low + high) / 2;
      if (luminance(channels.map((channel) => channel * value) as RGB) < limit) low = value;
      else high = value;
    }
    return (low + high) / 2;
  }

  const dark: number[] = [], light: number[] = [];
  for (let percent = 0; percent <= 100; percent++) {
    const channels = hueChannels.map((channel) => 1 - percent / 100 * channel) as RGB;
    dark.push(darkLimit > 0 ? 100 * (1 - brightness(darkLimit, channels)) : 100);
    light.push(lightLimit < luminance(channels) ? 100 * (1 - brightness(lightLimit, channels)) : 0);
  }
  return { dark, light };
}
