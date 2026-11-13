"""Render EMF / WMF / bitmap data to PNG using Windows GDI+ (built into every Windows), via ctypes.

No third party dependency. GDI+ plays back metafiles with anti-aliasing onto a transparent
ARGB bitmap, so vector front panels keep transparency and look sharp.
"""
import ctypes
import struct
import zlib
from ctypes import wintypes, byref, c_void_p, c_int, c_uint, c_float

_gdiplus = None
_token = None


class _StartupInput(ctypes.Structure):
    _fields_ = [("GdiplusVersion", c_uint), ("DebugEventCallback", c_void_p),
                ("SuppressBackgroundThread", wintypes.BOOL), ("SuppressExternalCodecs", wintypes.BOOL)]


class _RectF(ctypes.Structure):
    _fields_ = [("X", c_float), ("Y", c_float), ("Width", c_float), ("Height", c_float)]


class _Rect(ctypes.Structure):
    _fields_ = [("X", c_int), ("Y", c_int), ("Width", c_int), ("Height", c_int)]


class _BitmapData(ctypes.Structure):
    _fields_ = [("Width", c_uint), ("Height", c_uint), ("Stride", c_int), ("PixelFormat", c_int),
                ("Scan0", c_void_p), ("Reserved", ctypes.POINTER(c_uint))]


PixelFormat32bppARGB = 0x26200A
UnitPixel = 2


def _init():
    global _gdiplus, _token
    if _gdiplus is not None:
        return _gdiplus
    g = ctypes.WinDLL("gdiplus")
    si = _StartupInput(1, None, False, False)
    tok = ctypes.c_size_t()
    st = g.GdiplusStartup(byref(tok), byref(si), None)
    if st != 0:
        raise OSError("GdiplusStartup failed %d" % st)
    _token = tok
    _gdiplus = g
    gdi32 = ctypes.WinDLL("gdi32")
    gdi32.SetEnhMetaFileBits.restype = c_void_p
    gdi32.SetEnhMetaFileBits.argtypes = [c_uint, ctypes.c_char_p]
    gdi32.SetWinMetaFileBits.restype = c_void_p
    gdi32.SetWinMetaFileBits.argtypes = [c_uint, ctypes.c_char_p, c_void_p, c_void_p]
    gdi32.DeleteEnhMetaFile.argtypes = [c_void_p]
    g.GdipCreateMetafileFromEmf.argtypes = [c_void_p, wintypes.BOOL, ctypes.POINTER(c_void_p)]
    g.GdipCreateBitmapFromScan0.argtypes = [c_int, c_int, c_int, c_int, c_void_p, ctypes.POINTER(c_void_p)]
    g.GdipGetImageGraphicsContext.argtypes = [c_void_p, ctypes.POINTER(c_void_p)]
    g.GdipSetSmoothingMode.argtypes = [c_void_p, c_int]
    g.GdipSetInterpolationMode.argtypes = [c_void_p, c_int]
    g.GdipSetPixelOffsetMode.argtypes = [c_void_p, c_int]
    g.GdipSetTextRenderingHint.argtypes = [c_void_p, c_int]
    g.GdipGraphicsClear.argtypes = [c_void_p, c_uint]
    g.GdipDrawImageRectRect.argtypes = [c_void_p, c_void_p, c_float, c_float, c_float, c_float,
                                        c_float, c_float, c_float, c_float, c_int, c_void_p, c_void_p, c_void_p]
    g.GdipGetImageBounds.argtypes = [c_void_p, ctypes.POINTER(_RectF), ctypes.POINTER(c_int)]
    g.GdipDeleteGraphics.argtypes = [c_void_p]
    g.GdipDisposeImage.argtypes = [c_void_p]
    g.GdipBitmapLockBits.argtypes = [c_void_p, ctypes.POINTER(_Rect), c_uint, c_int, ctypes.POINTER(_BitmapData)]
    g.GdipBitmapUnlockBits.argtypes = [c_void_p, ctypes.POINTER(_BitmapData)]
    g.GdipCreateBitmapFromStream.argtypes = [c_void_p, ctypes.POINTER(c_void_p)]
    g.GdipGetImageWidth.argtypes = [c_void_p, ctypes.POINTER(c_uint)]
    g.GdipGetImageHeight.argtypes = [c_void_p, ctypes.POINTER(c_uint)]
    g._gdi32 = gdi32
    shl = ctypes.WinDLL("shlwapi")
    shl.SHCreateMemStream.restype = c_void_p
    shl.SHCreateMemStream.argtypes = [ctypes.c_char_p, c_uint]
    g._shl = shl
    return g


def _release_stream(p):
    # IUnknown::Release is vtable slot 2
    vtbl = ctypes.cast(ctypes.cast(p, ctypes.POINTER(c_void_p))[0], ctypes.POINTER(c_void_p))
    rel = ctypes.WINFUNCTYPE(c_uint, c_void_p)(vtbl[2])
    rel(p)


def sniff(data):
    """Return one of 'emf', 'wmf', 'png', 'jpeg', 'gif', 'bmp', 'dib', 'tiff' or None."""
    if len(data) < 8:
        return None
    if len(data) > 44 and data[40:44] == b" EMF":
        return "emf"
    if data[:4] == b"\xd7\xcd\xc6\x9a" or data[:4] in (b"\x01\x00\x09\x00", b"\x02\x00\x09\x00"):
        return "wmf"
    if data[:8] == b"\x89PNG\r\n\x1a\n":
        return "png"
    if data[:3] == b"\xff\xd8\xff":
        return "jpeg"
    if data[:4] in (b"GIF8",):
        return "gif"
    if data[:2] == b"BM":
        return "bmp"
    if data[:4] in (b"II*\x00", b"MM\x00*"):
        return "tiff"
    hdr = struct.unpack_from("<I", data, 0)[0]
    if hdr in (12, 40, 52, 56, 108, 124):
        return "dib"
    return None


def dib_to_bmp(data):
    hsize = struct.unpack_from("<I", data, 0)[0]
    if hsize == 12:
        bits = struct.unpack_from("<H", data, 10)[0]
        ncol = (1 << bits) if bits <= 8 else 0
        palsize = ncol * 3
    else:
        bits = struct.unpack_from("<H", data, 14)[0]
        compression = struct.unpack_from("<I", data, 16)[0]
        clrused = struct.unpack_from("<I", data, 32)[0]
        ncol = clrused if clrused else ((1 << bits) if bits <= 8 else 0)
        palsize = ncol * 4
        if compression == 3 and hsize == 40:
            palsize += 12
    off = 14 + hsize + palsize
    return b"BM" + struct.pack("<IHHI", 14 + len(data), 0, 0, off) + data


class Metafile:
    """Loaded metafile or bitmap image handle."""

    def __init__(self, data):
        g = _init()
        self.g = g
        self.kind = sniff(data)
        self.img = c_void_p()
        self._hemf = None
        self._stream = None
        if self.kind == "emf":
            h = g._gdi32.SetEnhMetaFileBits(len(data), data)
            if not h:
                raise ValueError("bad EMF")
            st = g.GdipCreateMetafileFromEmf(h, True, byref(self.img))
        elif self.kind == "wmf":
            d = data[22:] if data[:4] == b"\xd7\xcd\xc6\x9a" else data
            h = g._gdi32.SetWinMetaFileBits(len(d), d, None, None)
            if not h:
                raise ValueError("bad WMF")
            st = g.GdipCreateMetafileFromEmf(h, True, byref(self.img))
        else:
            if self.kind == "dib":
                data = dib_to_bmp(data)
            self._buf = data
            self._stream = g._shl.SHCreateMemStream(data, len(data))
            st = g.GdipCreateBitmapFromStream(self._stream, byref(self.img))
        if st != 0:
            raise ValueError("GDI+ could not load image (%s), status %d" % (self.kind, st))
        r = _RectF()
        unit = c_int()
        g.GdipGetImageBounds(self.img, byref(r), byref(unit))
        self.bounds = (r.X, r.Y, r.Width, r.Height)

    def is_vector(self):
        return self.kind in ("emf", "wmf")

    def native_size(self):
        return self.bounds[2], self.bounds[3]

    def render(self, width, height, src=None):
        """Render (optionally a sub rectangle src=(x,y,w,h) in fractions 0..1) to width x height RGBA bytes."""
        g = self.g
        width = max(1, int(round(width)))
        height = max(1, int(round(height)))
        bmp = c_void_p()
        st = g.GdipCreateBitmapFromScan0(width, height, 0, PixelFormat32bppARGB, None, byref(bmp))
        if st != 0:
            raise MemoryError("GdipCreateBitmapFromScan0 %d (%dx%d)" % (st, width, height))
        gr = c_void_p()
        g.GdipGetImageGraphicsContext(bmp, byref(gr))
        g.GdipSetSmoothingMode(gr, 4)        # AntiAlias
        g.GdipSetInterpolationMode(gr, 7)    # HighQualityBicubic
        g.GdipSetPixelOffsetMode(gr, 4)      # HighQuality
        g.GdipSetTextRenderingHint(gr, 4)    # AntiAliasGridFit
        g.GdipGraphicsClear(gr, 0)
        bx, by, bw, bh = self.bounds
        if src:
            sx, sy, sw, sh = bx + src[0] * bw, by + src[1] * bh, src[2] * bw, src[3] * bh
        else:
            sx, sy, sw, sh = bx, by, bw, bh
        st = g.GdipDrawImageRectRect(gr, self.img, 0.0, 0.0, float(width), float(height),
                                     sx, sy, sw, sh, UnitPixel, None, None, None)
        g.GdipDeleteGraphics(gr)
        rect = _Rect(0, 0, width, height)
        bd = _BitmapData()
        g.GdipBitmapLockBits(bmp, byref(rect), 1, PixelFormat32bppARGB, byref(bd))
        raw = ctypes.string_at(bd.Scan0, abs(bd.Stride) * height)
        stride = bd.Stride
        g.GdipBitmapUnlockBits(bmp, byref(bd))
        g.GdipDisposeImage(bmp)
        # BGRA -> RGBA
        rows = []
        for y in range(height):
            row = bytearray(raw[y * stride:y * stride + width * 4])
            row[0::4], row[2::4] = row[2::4], row[0::4]
            rows.append(bytes(row))
        return width, height, rows

    def close(self):
        if self.img:
            self.g.GdipDisposeImage(self.img)
            self.img = c_void_p()
        if self._stream:
            _release_stream(self._stream)
            self._stream = None

    def __del__(self):
        try:
            self.close()
        except Exception:
            pass


def encode_png(width, height, rows):
    raw = b"".join(b"\x00" + r for r in rows)
    def chunk(t, d):
        c = struct.pack(">I", len(d)) + t + d
        return c + struct.pack(">I", zlib.crc32(t + d) & 0xffffffff)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)) +
            chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


def is_opaque(rows):
    for r in rows:
        if r[3::4].count(255) != len(r) // 4:
            return False
    return True


def to_png(data, width, height, src=None):
    m = Metafile(data)
    try:
        w, h, rows = m.render(width, height, src)
    finally:
        m.close()
    return encode_png(w, h, rows)
