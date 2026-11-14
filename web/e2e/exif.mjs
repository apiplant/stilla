// A minimal EXIF writer for test pictures (no exiftool needed): when, where
// and with what, as an APP1 segment put after a JPEG's SOI.

const ASCII = 2, SHORT = 3, LONG = 4, RATIONAL = 5;

/** `tags`: [tag, type, value] with value a string (ASCII), number (SHORT/LONG)
 * or [num, den][] (RATIONAL). Returns the IFD bytes placed at `offset`. */
function ifd(tags, offset, next = 0) {
  tags = [...tags].sort((a, b) => a[0] - b[0]);
  const head = 2 + tags.length * 12 + 4;
  const out = [];
  const extra = [];
  const u16 = (n) => [n & 0xff, (n >> 8) & 0xff];
  const u32 = (n) => [n & 0xff, (n >> 8) & 0xff, (n >> 16) & 0xff, (n >>> 24) & 0xff];
  out.push(...u16(tags.length));
  for (const [tag, type, value] of tags) {
    let bytes;
    let count;
    if (type === ASCII) {
      bytes = [...Buffer.from(value + "\0", "latin1")];
      count = bytes.length;
    } else if (type === SHORT) {
      bytes = [...u16(value), 0, 0];
      count = 1;
    } else if (type === LONG) {
      bytes = u32(value);
      count = 1;
    } else {
      bytes = value.flatMap(([n, d]) => [...u32(n), ...u32(d)]);
      count = value.length;
    }
    out.push(...u16(tag), ...u16(type), ...u32(count));
    if (bytes.length <= 4) out.push(...bytes, ...Array(4 - bytes.length).fill(0));
    else {
      out.push(...u32(offset + head + extra.length));
      extra.push(...bytes);
      if (extra.length % 2) extra.push(0);
    }
  }
  out.push(...u32(next));
  return [...out, ...extra];
}

const dms = (v) => {
  const a = Math.abs(v);
  const d = Math.floor(a);
  const m = Math.floor((a - d) * 60);
  const s = Math.round(((a - d) * 60 - m) * 60 * 100);
  return [[d, 1], [m, 1], [s, 100]];
};

/** EXIF for `jpeg` (a Buffer): `{ taken: "2024:07:14 18:03:22", gps: [lat, lon],
 * make, model, f: 2.8, exposure: [1, 250], iso, focal }`. */
export function withExif(jpeg, e) {
  // TIFF header (little endian) then IFD0 at 8; Exif and GPS IFDs after it.
  const ifd0Tags = [[0x010f, ASCII, e.make ?? "Canon"], [0x0110, ASCII, e.model ?? "Canon EOS R5"], [0x0132, ASCII, e.taken]];
  const size0 = ifd([...ifd0Tags, [0x8769, LONG, 0], ...(e.gps ? [[0x8825, LONG, 0]] : [])], 8).length;
  const exifAt = 8 + size0;
  const exifTags = [
    [0x9003, ASCII, e.taken],
    [0x829d, RATIONAL, [[Math.round((e.f ?? 2.8) * 10), 10]]],
    [0x829a, RATIONAL, [e.exposure ?? [1, 250]]],
    [0x8827, SHORT, e.iso ?? 100],
    [0x920a, RATIONAL, [[Math.round((e.focal ?? 24) * 10), 10]]],
  ];
  const exifBytes = ifd(exifTags, exifAt);
  const gpsAt = exifAt + exifBytes.length;
  const gpsBytes = e.gps ? ifd([[0x0001, ASCII, e.gps[0] < 0 ? "S" : "N"], [0x0002, RATIONAL, dms(e.gps[0])], [0x0003, ASCII, e.gps[1] < 0 ? "W" : "E"], [0x0004, RATIONAL, dms(e.gps[1])]], gpsAt) : [];
  const ifd0Bytes = ifd([...ifd0Tags, [0x8769, LONG, exifAt], ...(e.gps ? [[0x8825, LONG, gpsAt]] : [])], 8);
  const tiff = Buffer.from([0x49, 0x49, 0x2a, 0x00, 8, 0, 0, 0, ...ifd0Bytes, ...exifBytes, ...gpsBytes]);
  const body = Buffer.concat([Buffer.from("Exif\0\0", "latin1"), tiff]);
  const len = body.length + 2;
  const app1 = Buffer.concat([Buffer.from([0xff, 0xe1, len >> 8, len & 0xff]), body]);
  return Buffer.concat([jpeg.subarray(0, 2), app1, jpeg.subarray(2)]);
}
