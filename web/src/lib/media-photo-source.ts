import { parse } from 'exifr';
import type { PhotoInfo } from './media-encode';

const FOURCC = {
  riff: 0x52494646, webp: 0x57454250, vp8: 0x56503820, vp8l: 0x5650384c,
  vp8x: 0x56503858, exif: 0x45584946,
};

function webpHeader(bytes: ArrayBuffer, view: DataView) {
  let dimensions: { width: number; height: number } | undefined;
  let exif: ArrayBuffer | undefined;
  for (let offset = 12; offset + 8 <= view.byteLength;) {
    const tag = view.getUint32(offset), length = view.getUint32(offset + 4, true);
    const start = offset + 8, end = start + length;
    if (end > view.byteLength) break;
    const byte = (i: number) => view.getUint8(start + i);
    const u24 = (i: number) => byte(i) + 256 * byte(i + 1) + 65536 * byte(i + 2);
    if (tag === FOURCC.vp8x && length >= 10) dimensions = { width: u24(4) + 1, height: u24(7) + 1 };
    else if (!dimensions && tag === FOURCC.vp8 && length >= 10) {
      dimensions = { width: view.getUint16(start + 6, true) & 0x3fff, height: view.getUint16(start + 8, true) & 0x3fff };
    } else if (!dimensions && tag === FOURCC.vp8l && length >= 5) {
      const packed = view.getUint32(start + 1, true);
      dimensions = { width: (packed & 0x3fff) + 1, height: ((packed >>> 14) & 0x3fff) + 1 };
    } else if (tag === FOURCC.exif) {
      // WebP EXIF is a bare TIFF. Some exporters additionally prefix Exif\0\0.
      const prefixed = length > 6 && view.getUint32(start) === 0x45786966 && view.getUint16(start + 4) === 0;
      exif = bytes.slice(start + (prefixed ? 6 : 0), end);
    }
    offset = end + (length & 1);
  }
  return dimensions && { ...dimensions, exif };
}

function jpegHeader(view: DataView) {
  for (let offset = 2; offset + 4 <= view.byteLength;) {
    if (view.getUint8(offset++) !== 0xff) break;
    while (offset + 3 < view.byteLength && view.getUint8(offset) === 0xff) offset++;
    const marker = view.getUint8(offset++), length = view.getUint16(offset);
    if (marker === 0xda || length < 2 || offset + length > view.byteLength) break;
    if (marker >= 0xc0 && marker <= 0xcf && ![0xc4, 0xc8, 0xcc].includes(marker) && length >= 8) {
      return { width: view.getUint16(offset + 5), height: view.getUint16(offset + 3) };
    }
    offset += length;
  }
}

function photoHeader(bytes: ArrayBuffer) {
  const view = new DataView(bytes);
  if (view.byteLength < 24) return;
  if (view.getUint32(0) === 0x89504e47 && view.getUint32(4) === 0x0d0a1a0a && view.getUint32(12) === 0x49484452) {
    return { width: view.getUint32(16), height: view.getUint32(20), exif: bytes };
  }
  if (view.getUint16(0) === 0xffd8) {
    const dimensions = jpegHeader(view);
    return dimensions && { ...dimensions, exif: bytes };
  }
  if (view.getUint32(0) === FOURCC.riff && view.getUint32(8) === FOURCC.webp) return webpHeader(bytes, view);
}

export function validatePhotoSize(width: number, height: number) {
  if (!width || !height || width > 10_000 || height > 10_000 || width * height > 32_000_000) {
    throw new Error('图片超过 3200 万像素或单边 10000 像素。');
  }
}

export async function readPhotoInfo(file: File): Promise<PhotoInfo> {
  const header = photoHeader(await file.arrayBuffer());
  if (!header) throw new Error('只支持可解码的 PNG、JPEG 或 WebP 图片。');
  validatePhotoSize(header.width, header.height);
  if (!header.exif) return {};
  try {
    const tags = await parse(header.exif, {
      pick: ['Make', 'Model', 'LensModel', 'FocalLength', 'FNumber', 'ExposureTime', 'ISO'],
      gps: false, xmp: false, iptc: false, icc: false,
    });
    const text = (value: unknown) => typeof value === 'string' ? value.replace(/[\u0000-\u001f\u007f-\u009f]/g, '').trim().slice(0, 120) || undefined : undefined;
    const number = (value: unknown) => typeof value === 'number' && Number.isFinite(value) && value > 0 ? value : undefined;
    const make = text(tags?.Make), model = text(tags?.Model);
    const camera = make && model && !model.toLowerCase().startsWith(make.toLowerCase()) ? text(make + ' ' + model) : model || make;
    const lens = text(tags?.LensModel), focal = number(tags?.FocalLength), aperture = number(tags?.FNumber);
    const time = number(tags?.ExposureTime), iso = number(tags?.ISO);
    const concise = (value: number) => String(Number(value.toPrecision(4)));
    return {
      camera, lens, focal_length: focal ? `${concise(focal)} mm` : undefined, aperture: aperture ? `f/${concise(aperture)}` : undefined,
      shutter: time ? (time < 1 ? `1/${Math.round(1 / time)} s` : `${concise(time)} s`) : undefined,
      iso: iso ? String(iso) : undefined,
    };
  } catch { return {}; } // Broken or missing optional EXIF must not prevent publishing.
}
