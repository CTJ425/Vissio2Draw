"""Low level reader for binary Visio files (.vss / .vsd / .vst, Visio 2003-2010 "v11" format).

Port of the stream/chunk walking logic of libvisio (MPL-2.0) to pure Python.
Produces a flat list of Chunk records that higher level code turns into a model.
"""
import struct
import olefile

VSD_TRAILER_STREAM = 0x14
VSD_COLORS = 0x16
VSD_FONTFACES = 0xd8
VSD_NAME_LIST2 = 0x32
VSD_NAMEIDX = 0xc9
VSD_NAMEIDX123 = 0x34

TRAILER_CHUNKS = {0x64, 0x65, 0x66, 0x69, 0x6a, 0x6b, 0x6f, 0x71, 0x92, 0xa9, 0xb4, 0xb6, 0xb9, 0xc7}


def decompress(buf):
    """LZ77 variant used by Visio (4096 byte ring buffer, initialised with zeros).

    The ring buffer always holds the last 4096 output bytes, so back references are resolved
    directly against the output buffer (much faster in Python)."""
    out = bytearray()
    off = 0
    n = len(buf)
    while off < n:
        flag = buf[off]
        off += 1
        if off > n - 1:
            break
        for bit in range(8):
            if off >= n:
                break
            if flag & (1 << bit):
                out.append(buf[off])
                off += 1
            else:
                if off > n - 2:
                    break
                a1 = buf[off]
                a2 = buf[off + 1]
                off += 2
                length = (a2 & 15) + 3
                ptr = ((a2 & 0xF0) << 4) | a1
                if ptr > 4078:
                    ptr -= 4078
                else:
                    ptr += 18
                pos = len(out)
                d = (pos - ptr) & 4095 or 4096
                src = pos - d
                if src >= 0 and length <= d:
                    out += out[src:src + length]
                else:
                    for j in range(length):
                        k = src + j
                        out.append(out[k] if k >= 0 else 0)
    return bytes(out)


class Pointer:
    __slots__ = ("type", "offset", "length", "format")

    def __init__(self, t, o, l, f):
        self.type, self.offset, self.length, self.format = t, o, l, f

    def __repr__(self):
        return "Ptr(t=0x%x off=%d len=%d fmt=0x%x)" % (self.type, self.offset, self.length, self.format)


class Chunk:
    """A parsed record. kind='stream' for stream starts, 'chunk' for chunks, 'end' for stream ends."""
    __slots__ = ("kind", "type", "id", "level", "data", "list", "trailer", "fmt")

    def __init__(self, kind, type_, id_, level, data=b"", list_=0, trailer=0, fmt=0):
        self.kind, self.type, self.id, self.level = kind, type_, id_, level
        self.data, self.list, self.trailer, self.fmt = data, list_, trailer, fmt

    def __repr__(self):
        return "%s%s 0x%02x id=%d lvl=%d len=%d" % ("  " * self.level, self.kind, self.type, self.id, self.level,
                                                     len(self.data))


class VsdReader:
    def __init__(self, path):
        ole = olefile.OleFileIO(path)
        self.doc = ole.openstream("VisioDocument").read()
        ole.close()
        self.version = self.doc[0x1A]
        if self.version < 11:
            raise ValueError("Unsupported binary Visio version %d (only Visio 2003-2010 format, v11, is supported)"
                             % self.version)
        self.records = []
        self._visited = set()

    def _ptr(self, data, pos):
        t, _, o, l, f = struct.unpack_from("<IIIIH", data, pos)
        return Pointer(t, o, l, f), pos + 18

    def _stream_bytes(self, ptr):
        raw = self.doc[ptr.offset:ptr.offset + ptr.length]
        if ptr.format & 2:
            return decompress(raw)
        return raw

    def parse(self):
        trailer, _ = self._ptr(self.doc, 0x24)
        data = self._stream_bytes(trailer)
        shift = 4 if trailer.format & 2 else 0
        self._handle_streams(data, shift, 0)
        return self.records

    def _handle_streams(self, data, shift, level):
        ptrs = {}
        order = []
        names, nameidx, fonts = {}, {}, {}
        try:
            off = struct.unpack_from("<I", data, shift)[0]
            pos = off + shift - 4
            list_size, count = struct.unpack_from("<Ii", data, pos)
            pos += 12
            for i in range(count):
                p, pos = self._ptr(data, pos)
                if p.type == 0:
                    continue
                if p.type == VSD_FONTFACES:
                    fonts[i] = p
                elif p.type == VSD_NAME_LIST2:
                    names[i] = p
                elif p.type in (VSD_NAMEIDX, VSD_NAMEIDX123):
                    nameidx[i] = p
                else:
                    ptrs[i] = p
            if list_size > 1:
                for _ in range(list_size):
                    order.append(struct.unpack_from("<I", data, pos)[0])
                    pos += 4
        except struct.error:
            order, ptrs, fonts, names = [], {}, {}, {}
        for d in (names, nameidx, fonts):
            for i in sorted(d):
                self._handle_stream(d[i], i, level + 1)
        for j in order:
            if j in ptrs:
                self._handle_stream(ptrs.pop(j), j, level + 1)
        for i in sorted(ptrs):
            self._handle_stream(ptrs[i], i, level + 1)

    def _handle_stream(self, ptr, idx, level):
        compressed = bool(ptr.format & 2)
        data = self._stream_bytes(ptr)
        shift = 4 if compressed else 0
        self.records.append(Chunk("stream", ptr.type, idx, level, fmt=ptr.format))
        hi = ptr.format >> 4
        if hi in (0x4, 0x5, 0x0):
            # blob: whole stream (after shift) is a single chunk body
            self.records.append(Chunk("blob", ptr.type, idx, level + 1, data[shift:]))
            if hi == 0x5 and ptr.type != VSD_COLORS:
                if ptr.offset not in self._visited:
                    self._visited.add(ptr.offset)
                    self._handle_streams(data, shift, level + 1)
        elif hi in (0xd, 0xc, 0x8):
            self._handle_chunks(data, level + 1)
        self.records.append(Chunk("end", ptr.type, idx, level))

    def _handle_chunks(self, data, level):
        pos = 0
        n = len(data)
        while pos < n:
            while pos < n and data[pos] == 0:
                pos += 1
            if pos >= n or pos + 19 > n:
                return
            ctype, cid, clist, dlen = struct.unpack_from("<IIII", data, pos)
            clevel, unknown = struct.unpack_from("<HB", data, pos + 16)
            pos += 19
            trailer = 0
            if clist != 0 or ctype in (0x71, 0x70, 0x6b, 0x6a, 0x69, 0x66, 0x65, 0x2c):
                trailer += 8
            if (clist != 0 or (clevel == 2 and unknown == 0x55) or
                    (clevel == 2 and unknown == 0x54 and ctype == 0xaa) or
                    (clevel == 3 and unknown != 0x50 and unknown != 0x54)):
                trailer += 4
            if ctype in TRAILER_CHUNKS and trailer != 12 and trailer != 4:
                trailer += 4
            if ctype in (0x1f, 0xc9, 0x2d, 0xd1):
                trailer = 0
            body = data[pos:pos + dlen]
            self.records.append(Chunk("chunk", ctype, cid, clevel + level, body, clist, trailer))
            pos += dlen + trailer
