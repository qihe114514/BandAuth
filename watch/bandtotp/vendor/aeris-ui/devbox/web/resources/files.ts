import { decodeBitmap, maxPixels, unpackBitmap, validBitmapSize, type Pixels } from './bitmap';

export type ResourceFile = { scope: 'project' | 'library'; path: string; size: number };
export const maxFileSize = 16 * 1024 * 1024;

const imageTypes: Record<string, string> = {
  png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', webp: 'image/webp',
  gif: 'image/gif', svg: 'image/svg+xml', bmp: 'image/bmp', ico: 'image/x-icon',
};
export const imageAccept = '.png,.jpg,.jpeg,.webp,.gif,.svg,.bmp,.ico,.bin,.lz4';

export function fileFormat(path: string) {
  const lower = path.toLowerCase();
  return lower.endsWith('.bin.lz4') ? 'bin.lz4' : lower.split('.').at(-1) ?? '';
}

export function fileKind(path: string) {
  const format = fileFormat(path);
  if (['font', 'ttf', 'otf', 'woff', 'woff2'].includes(format)) return 'font';
  return 'image';
}

export function supportsImage(name: string) {
  const format = fileFormat(name);
  return format === 'bin' || format === 'bin.lz4' || Object.hasOwn(imageTypes, format);
}

export async function fetchResource(entry: ResourceFile, signal: AbortSignal) {
  const response = await fetch('/devbox-resources?' + new URLSearchParams({ scope: entry.scope, file: entry.path }), {
    signal, cache: 'no-store',
  });
  if (response.status === 413) throw new Error('文件超过预览大小限制。');
  if (!response.ok) throw new Error('无法读取此资源。');
  return response.blob();
}

export function formatBytes(value: number) {
  if (value < 1024) return value.toLocaleString() + ' B';
  if (value < 1024 ** 2) return (value / 1024).toFixed(1) + ' KiB';
  return (value / 1024 ** 2).toFixed(1) + ' MiB';
}

export async function readImage(blob: Blob, name: string, sizing?: {
  width: number; height: number; fit: 'contain' | 'cover' | 'stretch';
}): Promise<Pixels> {
  const format = fileFormat(name);
  const limit = format === 'bin' ? maxPixels * 4 + 12 : maxFileSize;
  if (blob.size > limit) throw new Error('文件超过转换大小限制。');
  if (format === 'bin' || format === 'bin.lz4') {
    const bytes = new Uint8Array(await blob.arrayBuffer());
    const data = decodeBitmap(format === 'bin' ? bytes : unpackBitmap(bytes));
    if (!sizing || (sizing.width === data.width && sizing.height === data.height)) return data;
    return rasterImage(pixelCanvas(data), data.width, data.height, sizing);
  }
  const mime = Object.hasOwn(imageTypes, format) ? imageTypes[format] : undefined;
  if (!mime) throw new Error('无法读取这种图片格式。');
  const url = URL.createObjectURL(new Blob([blob], { type: mime }));
  try {
    const image = new Image();
    image.src = url;
    await image.decode();
    return rasterImage(image, image.naturalWidth, image.naturalHeight, sizing);
  } finally {
    URL.revokeObjectURL(url);
  }
}

export function resizePixels(pixels: Pixels, sizing: NonNullable<Parameters<typeof readImage>[2]>) {
  return rasterImage(pixelCanvas(pixels), pixels.width, pixels.height, sizing);
}

export async function readThumbnail(blob: Blob, name: string, edge: number) {
  const original = await readImage(blob, name);
  const scale = edge / Math.max(original.width, original.height);
  return scale >= 1 ? original : resizePixels(original, {
    width: Math.max(1, Math.round(original.width * scale)),
    height: Math.max(1, Math.round(original.height * scale)),
    fit: 'stretch',
  });
}

function rasterImage(image: CanvasImageSource, width: number, height: number, sizing?: Parameters<typeof readImage>[2]) {
  if (!validBitmapSize(width, height)) throw new Error('原图超出 LVGL 尺寸或 8 百万像素限制。');
  const w = sizing?.width ?? width, h = sizing?.height ?? height;
  if (!validBitmapSize(w, h)) throw new Error('输出超出 LVGL 尺寸或 8 百万像素限制。');
  const canvas = document.createElement('canvas');
  canvas.width = w;
  canvas.height = h;
  const context = canvas.getContext('2d')!;
  const fit = sizing?.fit ?? 'stretch';
  if (fit === 'stretch') context.drawImage(image, 0, 0, w, h);
  else {
    const scale = fit === 'cover' ? Math.max(w / width, h / height) : Math.min(w / width, h / height);
    const scaledWidth = width * scale, scaledHeight = height * scale;
    context.drawImage(image, (w - scaledWidth) / 2, (h - scaledHeight) / 2, scaledWidth, scaledHeight);
  }
  return context.getImageData(0, 0, w, h);
}

export function pixelCanvas({ width, height, data }: Pixels, canvas = document.createElement('canvas')) {
  canvas.width = width;
  canvas.height = height;
  const pixels = canvas.getContext('2d')!.createImageData(width, height);
  pixels.data.set(data);
  canvas.getContext('2d')!.putImageData(pixels, 0, 0);
  return canvas;
}
