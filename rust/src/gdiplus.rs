use std::ffi::c_void;
use std::sync::Once;

#[repr(C)]
struct StartupInput {
    gdiplus_version: u32,
    debug_event_callback: usize,
    suppress_background_thread: i32,
    suppress_external_codecs: i32,
}

#[repr(C)]
struct RectF {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

#[repr(C)]
struct Rect {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

#[repr(C)]
struct BitmapData {
    width: u32,
    height: u32,
    stride: i32,
    pixel_format: i32,
    scan0: *mut u8,
    reserved: usize,
}

const PIXEL_FORMAT_32BPP_ARGB: i32 = 0x26200A;
const UNIT_PIXEL: i32 = 2;

#[link(name = "gdiplus")]
#[link(name = "gdi32")]
#[link(name = "shlwapi")]
extern "system" {
    fn GdiplusStartup(
        token: *mut usize,
        input: *const StartupInput,
        output: *mut c_void,
    ) -> i32;
    fn SetEnhMetaFileBits(cbBuffer: u32, pbBuffer: *const u8) -> *mut c_void;
    fn SetWinMetaFileBits(
        cbBuffer: u32,
        pbBuffer: *const u8,
        hdcRef: *mut c_void,
        lpmfp: *const c_void,
    ) -> *mut c_void;
    fn DeleteEnhMetaFile(hemf: *mut c_void) -> i32;
    fn GdipCreateMetafileFromEmf(
        hEmf: *mut c_void,
        deleteEmf: i32,
        metafile: *mut *mut c_void,
    ) -> i32;
    fn GdipCreateBitmapFromScan0(
        width: i32,
        height: i32,
        stride: i32,
        format: i32,
        scan0: *mut u8,
        bitmap: *mut *mut c_void,
    ) -> i32;
    fn GdipGetImageGraphicsContext(image: *mut c_void, graphics: *mut *mut c_void) -> i32;
    fn GdipSetSmoothingMode(graphics: *mut c_void, mode: i32) -> i32;
    fn GdipSetInterpolationMode(graphics: *mut c_void, mode: i32) -> i32;
    fn GdipSetPixelOffsetMode(graphics: *mut c_void, mode: i32) -> i32;
    fn GdipSetTextRenderingHint(graphics: *mut c_void, mode: i32) -> i32;
    fn GdipGraphicsClear(graphics: *mut c_void, color: u32) -> i32;
    fn GdipDrawImageRectRect(
        graphics: *mut c_void,
        image: *mut c_void,
        dstx: f32,
        dststy: f32,
        dstwidth: f32,
        dstheight: f32,
        srcx: f32,
        srcy: f32,
        srcwidth: f32,
        srcheight: f32,
        srcUnit: i32,
        imageAttributes: *mut c_void,
        callback: usize,
        callbackData: usize,
    ) -> i32;
    fn GdipGetImageBounds(
        image: *mut c_void,
        srcRect: *mut RectF,
        srcUnit: *mut i32,
    ) -> i32;
    fn GdipDeleteGraphics(graphics: *mut c_void) -> i32;
    fn GdipDisposeImage(image: *mut c_void) -> i32;
    fn GdipBitmapLockBits(
        bitmap: *mut c_void,
        rect: *const Rect,
        flags: u32,
        format: i32,
        lockedBitmapData: *mut BitmapData,
    ) -> i32;
    fn GdipBitmapUnlockBits(bitmap: *mut c_void, lockedBitmapData: *mut BitmapData) -> i32;
    fn SHCreateMemStream(pInit: *const u8, cbInit: u32) -> *mut c_void;
    fn GdipCreateBitmapFromStream(stream: *mut c_void, bitmap: *mut *mut c_void) -> i32;
}

static GDI_INIT: Once = Once::new();

fn init_gdiplus() {
    GDI_INIT.call_once(|| {
        let input = StartupInput {
            gdiplus_version: 1,
            debug_event_callback: 0,
            suppress_background_thread: 0,
            suppress_external_codecs: 0,
        };
        let mut token = 0usize;
        unsafe {
            let status = GdiplusStartup(&mut token, &input, std::ptr::null_mut());
            if status != 0 {
                eprintln!("Warning: GdiplusStartup returned status {}", status);
            }
        }
    });
}

unsafe fn release_stream(stream: *mut c_void) {
    if !stream.is_null() {
        let vtbl = *(stream as *mut *mut usize);
        let release_fn: extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*vtbl.add(2));
        release_fn(stream);
    }
}

pub fn sniff_image_format(data: &[u8]) -> Option<&'static str> {
    if data.len() < 8 {
        return None;
    }
    if data.len() > 44 && &data[40..44] == b" EMF" {
        return Some("emf");
    }
    if data.starts_with(b"\xd7\xcd\xc6\x9a")
        || data.starts_with(b"\x01\x00\x09\x00")
        || data.starts_with(b"\x02\x00\x09\x00")
    {
        return Some("wmf");
    }
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some("png");
    }
    if data.starts_with(b"\xff\xd8\xff") {
        return Some("jpeg");
    }
    if data.starts_with(b"GIF8") {
        return Some("gif");
    }
    if data.starts_with(b"BM") {
        return Some("bmp");
    }
    if data.starts_with(b"II*\x00") || data.starts_with(b"MM\x00*") {
        return Some("tiff");
    }
    if data.len() >= 4 {
        let hdr = u32::from_le_bytes(data[0..4].try_into().unwrap());
        if matches!(hdr, 12 | 40 | 52 | 56 | 108 | 124) {
            return Some("dib");
        }
    }
    None
}

pub fn dib_to_bmp(data: &[u8]) -> Vec<u8> {
    if data.len() < 4 {
        return data.to_vec();
    }
    let hsize = u32::from_le_bytes(data[0..4].try_into().unwrap()) as usize;
    let palsize = if hsize == 12 {
        if data.len() >= 12 {
            let bits = u16::from_le_bytes(data[10..12].try_into().unwrap());
            let ncol = if bits <= 8 { 1usize << bits } else { 0 };
            ncol * 3
        } else {
            0
        }
    } else if data.len() >= 36 {
        let bits = u16::from_le_bytes(data[14..16].try_into().unwrap());
        let compression = u32::from_le_bytes(data[16..20].try_into().unwrap());
        let clrused = u32::from_le_bytes(data[32..36].try_into().unwrap()) as usize;
        let ncol = if clrused != 0 {
            clrused
        } else if bits <= 8 {
            1usize << bits
        } else {
            0
        };
        let mut ps = ncol * 4;
        if compression == 3 && hsize == 40 {
            ps += 12;
        }
        ps
    } else {
        0
    };

    let off = (14 + hsize + palsize) as u32;
    let total_len = (14 + data.len()) as u32;

    let mut bmp = Vec::with_capacity(14 + data.len());
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&total_len.to_le_bytes());
    bmp.extend_from_slice(&0u16.to_le_bytes());
    bmp.extend_from_slice(&0u16.to_le_bytes());
    bmp.extend_from_slice(&off.to_le_bytes());
    bmp.extend_from_slice(data);
    bmp
}

pub struct Metafile {
    pub kind: Option<&'static str>,
    img: *mut c_void,
    stream: *mut c_void,
    pub bounds: (f32, f32, f32, f32),
}

impl Metafile {
    pub fn new(data: &[u8]) -> Result<Self, String> {
        init_gdiplus();
        let kind = sniff_image_format(data);
        let mut img: *mut c_void = std::ptr::null_mut();
        let mut stream: *mut c_void = std::ptr::null_mut();

        match kind {
            Some("emf") => unsafe {
                let h = SetEnhMetaFileBits(data.len() as u32, data.as_ptr());
                if h.is_null() {
                    return Err("Failed SetEnhMetaFileBits".to_string());
                }
                let st = GdipCreateMetafileFromEmf(h, 1, &mut img);
                if st != 0 {
                    return Err(format!("GdipCreateMetafileFromEmf failed: {}", st));
                }
            },
            Some("wmf") => unsafe {
                let d = if data.starts_with(b"\xd7\xcd\xc6\x9a") && data.len() > 22 {
                    &data[22..]
                } else {
                    data
                };
                let h = SetWinMetaFileBits(
                    d.len() as u32,
                    d.as_ptr(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                );
                if h.is_null() {
                    return Err("Failed SetWinMetaFileBits".to_string());
                }
                let st = GdipCreateMetafileFromEmf(h, 1, &mut img);
                if st != 0 {
                    return Err(format!("GdipCreateMetafileFromEmf (wmf) failed: {}", st));
                }
            },
            _ => {
                let buf = if kind == Some("dib") {
                    dib_to_bmp(data)
                } else {
                    data.to_vec()
                };

                unsafe {
                    stream = SHCreateMemStream(buf.as_ptr(), buf.len() as u32);
                    if stream.is_null() {
                        return Err("SHCreateMemStream failed".to_string());
                    }
                    let st = GdipCreateBitmapFromStream(stream, &mut img);
                    if st != 0 {
                        release_stream(stream);
                        return Err(format!("GdipCreateBitmapFromStream failed: {}", st));
                    }
                }
            }
        }

        let mut r = RectF {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
        };
        let mut unit = 0i32;
        unsafe {
            GdipGetImageBounds(img, &mut r, &mut unit);
        }

        Ok(Self {
            kind,
            img,
            stream,
            bounds: (r.x, r.y, r.width, r.height),
        })
    }

    pub fn render(&self, width: u32, height: u32) -> Result<Vec<u8>, String> {
        let width = width.max(1);
        let height = height.max(1);
        let mut bmp: *mut c_void = std::ptr::null_mut();

        unsafe {
            let st = GdipCreateBitmapFromScan0(
                width as i32,
                height as i32,
                0,
                PIXEL_FORMAT_32BPP_ARGB,
                std::ptr::null_mut(),
                &mut bmp,
            );
            if st != 0 {
                return Err(format!("GdipCreateBitmapFromScan0 failed: {}", st));
            }

            let mut gr: *mut c_void = std::ptr::null_mut();
            GdipGetImageGraphicsContext(bmp, &mut gr);
            GdipSetSmoothingMode(gr, 4); // AntiAlias
            GdipSetInterpolationMode(gr, 7); // HighQualityBicubic
            GdipSetPixelOffsetMode(gr, 4); // HighQuality
            GdipSetTextRenderingHint(gr, 4); // AntiAliasGridFit
            GdipGraphicsClear(gr, 0); // Transparent

            let (bx, by, bw, bh) = self.bounds;
            GdipDrawImageRectRect(
                gr,
                self.img,
                0.0,
                0.0,
                width as f32,
                height as f32,
                bx,
                by,
                bw,
                bh,
                UNIT_PIXEL,
                std::ptr::null_mut(),
                0,
                0,
            );
            GdipDeleteGraphics(gr);

            let rect = Rect {
                x: 0,
                y: 0,
                width: width as i32,
                height: height as i32,
            };
            let mut bd = BitmapData {
                width: 0,
                height: 0,
                stride: 0,
                pixel_format: 0,
                scan0: std::ptr::null_mut(),
                reserved: 0,
            };
            GdipBitmapLockBits(bmp, &rect, 1, PIXEL_FORMAT_32BPP_ARGB, &mut bd);

            let stride = bd.stride.abs() as usize;
            let mut rgba = Vec::with_capacity((width * height * 4) as usize);

            for y in 0..(height as usize) {
                let row_ptr = bd.scan0.add(y * stride);
                for x in 0..(width as usize) {
                    let px_ptr = row_ptr.add(x * 4);
                    let b = *px_ptr;
                    let g = *px_ptr.add(1);
                    let r = *px_ptr.add(2);
                    let a = *px_ptr.add(3);
                    rgba.push(r);
                    rgba.push(g);
                    rgba.push(b);
                    rgba.push(a);
                }
            }

            GdipBitmapUnlockBits(bmp, &mut bd);
            GdipDisposeImage(bmp);

            encode_png(width, height, &rgba)
        }
    }
}

impl Drop for Metafile {
    fn drop(&mut self) {
        unsafe {
            if !self.img.is_null() {
                GdipDisposeImage(self.img);
                self.img = std::ptr::null_mut();
            }
            if !self.stream.is_null() {
                release_stream(self.stream);
                self.stream = std::ptr::null_mut();
            }
        }
    }
}

pub fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Best);
        encoder.set_filter(png::FilterType::NoFilter);
        let mut writer = encoder
            .write_header()
            .map_err(|e| format!("PNG header error: {}", e))?;
        writer
            .write_image_data(rgba)
            .map_err(|e| format!("PNG write data error: {}", e))?;
    }
    Ok(out)
}

pub fn to_png(data: &[u8], width: u32, height: u32) -> Result<Vec<u8>, String> {
    let meta = Metafile::new(data)?;
    meta.render(width, height)
}
