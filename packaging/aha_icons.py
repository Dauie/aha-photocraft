"""Aha Studio native icon checks. Python 3.12+, Pillow 12.1.1. Read-only."""
import hashlib
import io
import json
import struct
from pathlib import Path

from PIL import Image

ICO = (16, 20, 24, 32, 40, 48, 64, 128, 256)
MAC = dict(zip('icp4 icp5 icp6 ic07 ic08 ic09 ic10 ic11 ic12 ic13 ic14'.split(),
               (16, 32, 64, 128, 256, 512, 1024, 32, 64, 256, 512), strict=True))


def digest(blob):
    return hashlib.sha256(blob).hexdigest()


def decode(blob, size, *, overtone_mac16=False):
    image = Image.open(io.BytesIO(blob), formats=['PNG'])
    if image.mode != 'RGBA' or image.size != (size, size) or image.is_animated:
        raise ValueError(f'Expected single RGBA {size}px square')
    image.load()
    alpha = image.getchannel('A')
    if overtone_mac16:
        # Independent reduction of the native Overtone alpha plane, not an opacity adjustment.
        mask = '292452bde5ff18d9cff80d5adfedbf9fdd55d538f34eb30fb0ef836d555e7aaa'
        if size != 16 or alpha.getextrema() != (0, 237) or digest(alpha.tobytes()) != mask:
            raise ValueError('Wrong Overtone ICNS alpha mask')
    elif alpha.getextrema() != (0, 255):
        raise ValueError('Lost alpha range')
    return image


def png(image):
    out = io.BytesIO()
    image.save(out, 'PNG')
    return out.getvalue()


def night(image):
    # Never modify or independently re-sample the opacity mask.
    return image.point([round(0.8 * i) for i in range(256)] * 3 + list(range(256)))


def scale(source, px):
    return source.resize((px, px), Image.Resampling.LANCZOS)


def family(master, sizes):
    padded = Image.new('RGBA', (1024, 1024))
    padded.paste(scale(master, 824), (100, 100))
    return ({px: sizes[px] if px in sizes else scale(master, px) for px in ICO},
            {px: scale(padded, px) for px in sorted(set(MAC.values()))})


def ico(images):
    table = bytearray(struct.pack('<HHH', 0, 1, len(ICO)))
    payload = bytearray()
    for px in ICO:
        blob = png(images[px])
        table.extend(struct.pack('<BBBBHHII', px % 256, px % 256, 0, 0, 1, 32,
                                 len(blob), 6 + 16 * len(ICO) + len(payload)))
        payload.extend(blob)
    return bytes(table + payload)


def icns(images):
    body = bytearray()
    for tag, px in MAC.items():
        blob = png(images[px])
        body.extend(struct.pack('>4sI', tag.encode(), 8 + len(blob)) + blob)
    return struct.pack('>4sI', b'icns', 8 + len(body)) + body


def derive(name, master, sizes, source, stem):
    windows, mac = family(master, sizes)
    files = {}
    for suffix, op in [('', lambda img: img), ('-nightly', night)]:
        prefix = name + suffix
        files[prefix + '.ico'] = ico({n: op(im) for n, im in windows.items()})
        files[prefix + '.icns'] = icns({n: op(im) for n, im in mac.items()})
        if suffix:
            files[prefix + '-1024.png'] = png(op(mac[1024]))
            files[prefix + '.png'] = png(op(master if name == 'soundcraft' else sizes[256]))
            files[f'hicolor/256x256/apps/{stem}.nightly.png'] = png(op(sizes[256]))
            if name == 'soundcraft':
                files[f'hicolor/256x256/apps/{source}-nightly.png'] = png(op(sizes[256]))
                files[prefix + '-macos-512.png'] = png(op(mac[512]))
        elif name not in ('photocraft', 'deckcraft'):
            files[prefix + '-macos-512.png'] = png(mac[512])
    return files


def check(root):
    proof = json.loads((root / 'nightly-provenance.json').read_bytes())
    name, stem = proof['source_name'], proof['channels'][0]['app_id']
    legacy = 'ai.storyteller.' + name
    if digest(Path(__file__).read_bytes()) != proof['generator']['sha256']:
        raise ValueError('Icon checker drift')
    for p, row in proof['assets'].items():
        if digest((root / p).read_bytes()) != row['sha256']:
            raise ValueError('Pinned artwork changed: ' + p)
    sizes = {n: decode((root / f'hicolor/{n}x{n}/apps/{legacy}.png').read_bytes(), n)
             for n in (16, 24, 32, 48, 64, 128, 256)}
    master = decode((root / (name + '-1024.png')).read_bytes(), 1024)
    masks = {}
    for p, b in derive(name, master, sizes, legacy, stem).items():
        actual = (root / p).read_bytes()
        if actual != b:
            raise ValueError('Icon bytes do not match source: ' + p)
        if not p.endswith('.icns'):
            continue
        if struct.unpack_from('>4sI', actual) != (b'icns', len(actual)):
            raise ValueError('Invalid ICNS header')
        cursor = 8
        for tag, n in MAC.items():
            kind, size = struct.unpack_from('>4sI', actual, cursor)
            if kind != tag.encode() or size <= 8 or cursor + size > len(actual):
                raise ValueError('Invalid ICNS slot: ' + tag)
            frame = actual[cursor + 8:cursor + size]
            decoded = decode(frame, n, overtone_mac16=(name == 'soundcraft' and n == 16))
            # Both icp4 frames must have the original-derived mask, not just equal extrema.
            masks[p, tag] = decoded.getchannel('A').tobytes()
            cursor += size
        if cursor != len(actual):
            raise ValueError('Unexpected ICNS content')
    for tag in MAC:
        if masks[name + '.icns', tag] != masks[name + '-nightly.icns', tag]:
            raise ValueError('Nightly alpha drift: ' + tag)


if __name__ == '__main__':
    check(Path(__file__).resolve().parents[1] / 'assets/app-icon')
