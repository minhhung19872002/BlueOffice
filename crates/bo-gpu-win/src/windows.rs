use crate::{Driver, TextRendering};
use std::{
    cell::{Cell, RefCell},
    marker::PhantomData,
    rc::Rc,
};
use windows::core::Interface;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Device, ID2D1DeviceContext, ID2D1Factory1, ID2D1Image,
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_CPU_READ, D2D1_BITMAP_OPTIONS_TARGET,
    D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_MAP_OPTIONS_READ,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_CREATE_DEVICE_SINGLETHREADED, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::{IDXGIAdapter, IDXGIDevice};

mod image18;
mod page;
mod soft_mask;
mod surface;
pub use surface::{FontSpec, Frame, PageBitmap, WindowSurface};

pub(crate) fn system_cleartype() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETFONTSMOOTHING, SPI_GETFONTSMOOTHINGTYPE,
        SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };
    // FE_FONTSMOOTHINGCLEARTYPE (WinUser.h).
    const CLEARTYPE: u32 = 2;
    let mut on = windows::core::BOOL(0);
    let mut kind = 0_u32;
    // SAFETY: both out pointers refer to live locals of the documented types.
    unsafe {
        SystemParametersInfoW(
            SPI_GETFONTSMOOTHING,
            0,
            Some((&raw mut on).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
            && on.as_bool()
            && SystemParametersInfoW(
                SPI_GETFONTSMOOTHINGTYPE,
                0,
                Some((&raw mut kind).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
            .is_ok()
            && kind == CLEARTYPE
    }
}

/// Interface text layouts by (text, family, size bits, weight, italic, underline).
type UiLayouts = std::collections::HashMap<
    (String, String, u32, u16, bool, bool),
    windows::Win32::Graphics::DirectWrite::IDWriteTextLayout,
>;

/// Interface layers by id: (content key, rectangle in device pixels, image).
type UiLayers = std::collections::HashMap<
    usize,
    (
        u64,
        [i32; 4],
        windows::Win32::Graphics::Direct2D::ID2D1Bitmap1,
    ),
>;

/// A Direct2D context backed by a Direct3D device. It is not yet connected to a surface.
pub struct Device {
    // Retain all parent COM objects for the lifetime of the context.
    d3d: ID3D11Device,
    factory: ID2D1Factory1,
    _device: ID2D1Device,
    context: ID2D1DeviceContext,
    driver: Driver,
    // DirectWrite faces reused across pages; independent of the Direct2D objects above.
    faces: RefCell<bo_dwrite::FaceCache>,
    text: RefCell<TextRendering>,
    monitor: Cell<isize>,
    pixel_geometry: Cell<Option<windows::Win32::Graphics::DirectWrite::DWRITE_PIXEL_GEOMETRY>>,
    // Interface text formats by (family, size bits, weight, italic), see surface.rs.
    ui_formats: RefCell<
        std::collections::HashMap<
            (String, u32, u16, bool),
            windows::Win32::Graphics::DirectWrite::IDWriteTextFormat,
        >,
    >,
    // Document text rendering parameters (serif, sans-serif faces), see
    // `Device::apply_text_rendering`; `None` keeps one setting for every face.
    text_params: RefCell<
        Option<(
            windows::Win32::Graphics::DirectWrite::IDWriteRenderingParams,
            windows::Win32::Graphics::DirectWrite::IDWriteRenderingParams,
        )>,
    >,
    // Interface text layouts and path geometries reused across frames (keystrokes redraw
    // the same ribbon labels and icons), see surface.rs.
    ui_layouts: RefCell<UiLayouts>,
    ui_geoms: RefCell<
        std::collections::HashMap<u64, windows::Win32::Graphics::Direct2D::ID2D1PathGeometry1>,
    >,
    // Rendering parameters for interface text, see `Device::apply_ui_text`.
    ui_params: RefCell<Option<windows::Win32::Graphics::DirectWrite::IDWriteRenderingParams>>,
    // One solid brush recoloured for every interface draw, and the round-cap stroke style of
    // interface paths (creating them per call cost about half of a frame's interface time).
    ui_brush: RefCell<Option<windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush>>,
    ui_stroke: RefCell<Option<windows::Win32::Graphics::Direct2D::ID2D1StrokeStyle>>,
    // Cached interface layers (ribbon, status bar) by id: content key, device-pixel
    // rectangle and image; and the frame's target while a layer is drawn. See surface.rs.
    ui_layers: RefCell<UiLayers>,
    ui_layer_target: RefCell<Option<windows::Win32::Graphics::Direct2D::ID2D1Image>>,
    // A single-threaded Direct2D factory and its resources must remain on their creating thread.
    _thread_bound: PhantomData<Rc<()>>,
}

impl Device {
    /// Create a hardware device, falling back to WARP if the hardware driver is unavailable.
    pub fn new() -> Result<Self, String> {
        // `BO_GPU_WARP=1`: the software rasterizer (memory measurements).
        if std::env::var("BO_GPU_WARP").as_deref() == Ok("1") {
            return Self::create(D3D_DRIVER_TYPE_WARP, Driver::Software);
        }
        Self::create(D3D_DRIVER_TYPE_HARDWARE, Driver::Hardware)
            .or_else(|_| Self::create(D3D_DRIVER_TYPE_WARP, Driver::Software))
    }

    /// Wait until the GPU has finished the work submitted so far; the time waited in
    /// milliseconds (performance logging only: it stalls the calling thread).
    pub fn wait_gpu_ms(&self) -> f64 {
        use windows::Win32::Graphics::Direct3D11::{D3D11_QUERY_DESC, D3D11_QUERY_EVENT};
        let start = std::time::Instant::now();
        // SAFETY: the query and the immediate context are owned COM objects of this device;
        // GetData writes one BOOL into `done`.
        unsafe {
            let desc = D3D11_QUERY_DESC {
                Query: D3D11_QUERY_EVENT,
                MiscFlags: 0,
            };
            let mut query = None;
            if self.d3d.CreateQuery(&desc, Some(&mut query)).is_err() {
                return 0.0;
            }
            let Some(query) = query else { return 0.0 };
            let Ok(ctx) = self.d3d.GetImmediateContext() else {
                return 0.0;
            };
            ctx.End(&query);
            let mut done = windows::core::BOOL(0);
            while start.elapsed().as_millis() < 200 {
                let r = ctx.GetData(
                    &query,
                    Some(std::ptr::from_mut(&mut done).cast()),
                    std::mem::size_of::<windows::core::BOOL>() as u32,
                    0,
                );
                if r.is_ok() && done.as_bool() {
                    break;
                }
                std::thread::yield_now();
            }
        }
        start.elapsed().as_secs_f64() * 1e3
    }

    /// Choose how later pages antialias text.
    pub fn set_text_rendering(&self, mode: TextRendering) {
        *self.text.borrow_mut() = mode;
    }

    /// How pages antialias text now.
    pub fn text_rendering(&self) -> TextRendering {
        *self.text.borrow()
    }

    /// Use the pixel geometry of the monitor containing `hwnd` for document text.
    /// Returns true if the geometry changed and cached page images need repainting.
    pub fn update_window_monitor(&self, hwnd: isize) -> Result<bool, String> {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::Graphics::DirectWrite::{
            DWriteCreateFactory, IDWriteFactory, DWRITE_FACTORY_TYPE_SHARED,
        };
        use windows::Win32::Graphics::Gdi::{MonitorFromWindow, MONITOR_DEFAULTTONEAREST};
        // SAFETY: these APIs inspect a window handle and return owned rendering parameters.
        unsafe {
            let monitor = MonitorFromWindow(HWND(hwnd as _), MONITOR_DEFAULTTONEAREST);
            let id = monitor.0 as isize;
            if id == 0 {
                return Err("no monitor for window".into());
            }
            if self.monitor.get() == id {
                return Ok(false);
            }
            let factory: IDWriteFactory =
                DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).map_err(|e| e.to_string())?;
            let geometry = factory
                .CreateMonitorRenderingParams(monitor)
                .map_err(|e| e.to_string())?
                .GetPixelGeometry();
            let changed = self.pixel_geometry.replace(Some(geometry)) != Some(geometry);
            if changed {
                *self.ui_params.borrow_mut() = None;
            }
            self.monitor.set(id);
            Ok(changed)
        }
    }

    /// Number of DirectWrite font faces kept for later pages.
    pub fn cached_faces(&self) -> usize {
        self.faces.borrow().len()
    }

    /// Returns the driver chosen during device creation.
    pub fn driver(&self) -> Driver {
        self.driver
    }

    /// Draw a DirectWrite glyph run to a small offscreen surface and count non-white pixels.
    /// This diagnostic does not draw a document or connect the surface to a window.
    pub fn verify_text(&self, font: &[u8], glyphs: &[bo_dwrite::Glyph]) -> Result<usize, String> {
        // SAFETY: COM objects own both bitmaps; the glyph-run callback holds its font and glyph
        // arrays throughout DrawGlyphRun. Mapped memory is read only while mapped and unmapped.
        unsafe {
            let size = D2D_SIZE_U {
                width: 64,
                height: 64,
            };
            let pixel = D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            };
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: pixel,
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                ..Default::default()
            };
            let target = self
                .context
                .CreateBitmap(size, None, 0, &props)
                .map_err(|e| e.to_string())?;
            let white = D2D1_COLOR_F {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            };
            let black = D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            };
            let brush = self
                .context
                .CreateSolidColorBrush(&black, None)
                .map_err(|e| e.to_string())?;
            let run = bo_dwrite::PreparedGlyphRun::new(font, 0, glyphs, 20.0)?;
            self.context.SetTarget(&target);
            self.context.BeginDraw();
            self.context.Clear(Some(&white));
            self.context.DrawGlyphRun(
                windows_numerics::Vector2 { X: 8.0, Y: 40.0 },
                run.as_raw(),
                None,
                &brush,
                DWRITE_MEASURING_MODE_NATURAL,
            );
            let ended = self.context.EndDraw(None, None);
            self.context.SetTarget(None::<&ID2D1Image>);
            ended.map_err(|e| e.to_string())?;
            let read_props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: pixel,
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            };
            let read = self
                .context
                .CreateBitmap(size, None, 0, &read_props)
                .map_err(|e| e.to_string())?;
            read.CopyFromBitmap(None, &target, None)
                .map_err(|e| e.to_string())?;
            let mapped = read.Map(D2D1_MAP_OPTIONS_READ).map_err(|e| e.to_string())?;
            if mapped.bits.is_null() || mapped.pitch < 256 {
                read.Unmap().map_err(|e| e.to_string())?;
                return Err("invalid mapped Direct2D surface".into());
            }
            let mut ink = 0;
            for y in 0..64_usize {
                for x in 0..64_usize {
                    let ptr = mapped.bits.add(y * mapped.pitch as usize + x * 4);
                    if *ptr != 255 || *ptr.add(1) != 255 || *ptr.add(2) != 255 {
                        ink += 1;
                    }
                }
            }
            read.Unmap().map_err(|e| e.to_string())?;
            Ok(ink)
        }
    }

    /// Draw an opaque red rectangle on white offscreen and read two BGRA pixels for diagnostics.
    ///
    /// This verifies a small offscreen path only; it is not a document renderer or a window surface.
    pub fn verify_offscreen(&self) -> Result<([u8; 4], [u8; 4]), String> {
        // SAFETY: Direct2D owns both bitmaps. The mapped pointer is read only while mapped,
        // with dimensions and row pitch checked before indexing, and is unmapped before return.
        unsafe {
            let size = D2D_SIZE_U {
                width: 16,
                height: 16,
            };
            let pixel = D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            };
            let target_props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: pixel,
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                ..Default::default()
            };
            let target = self
                .context
                .CreateBitmap(size, None, 0, &target_props)
                .map_err(|e| e.to_string())?;
            let white = D2D1_COLOR_F {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            };
            let red = D2D1_COLOR_F {
                r: 1.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            };
            let brush = self
                .context
                .CreateSolidColorBrush(&red, None)
                .map_err(|e| e.to_string())?;
            self.context.SetTarget(&target);
            self.context.BeginDraw();
            self.context.Clear(Some(&white));
            self.context.FillRectangle(
                &D2D_RECT_F {
                    left: 4.0,
                    top: 4.0,
                    right: 12.0,
                    bottom: 12.0,
                },
                &brush,
            );
            let ended = self.context.EndDraw(None, None);
            self.context.SetTarget(None::<&ID2D1Image>);
            ended.map_err(|e| e.to_string())?;
            let read_props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: pixel,
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            };
            let read = self
                .context
                .CreateBitmap(size, None, 0, &read_props)
                .map_err(|e| e.to_string())?;
            read.CopyFromBitmap(None, &target, None)
                .map_err(|e| e.to_string())?;
            let mapped = read.Map(D2D1_MAP_OPTIONS_READ).map_err(|e| e.to_string())?;
            if mapped.bits.is_null() || mapped.pitch < 64 {
                read.Unmap().map_err(|e| e.to_string())?;
                return Err("invalid mapped Direct2D surface".into());
            }
            let sample = |x: usize, y: usize| -> [u8; 4] {
                let ptr = mapped.bits.add(y * mapped.pitch as usize + x * 4);
                [*ptr, *ptr.add(1), *ptr.add(2), *ptr.add(3)]
            };
            let result = (sample(0, 0), sample(8, 8));
            read.Unmap().map_err(|e| e.to_string())?;
            Ok(result)
        }
    }

    fn create(kind: D3D_DRIVER_TYPE, driver: Driver) -> Result<Self, String> {
        // SAFETY: all out pointers refer to live local COM option slots; the generated bindings
        // check HRESULTs and own each returned interface. Parent objects outlive the context.
        unsafe {
            let mut d3d = None;
            D3D11CreateDevice(
                None::<&IDXGIAdapter>,
                kind,
                HMODULE::default(),
                // `BO_GPU_SINGLETHREADED=1`: a device without its own locking (memory
                // measurements of BlueReader round 8; every caller draws on one thread).
                if std::env::var("BO_GPU_SINGLETHREADED").as_deref() == Ok("1") {
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_SINGLETHREADED
                } else {
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT
                },
                None,
                D3D11_SDK_VERSION,
                Some(&mut d3d),
                None,
                None,
            )
            .map_err(|e| e.to_string())?;
            let d3d = d3d.ok_or("Direct3D returned no device")?;
            mem_mark("d3d11");
            let dxgi: IDXGIDevice = d3d.cast().map_err(|e| e.to_string())?;
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
                .map_err(|e| e.to_string())?;
            let device = factory.CreateDevice(&dxgi).map_err(|e| e.to_string())?;
            let context = device
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
                .map_err(|e| e.to_string())?;
            mem_mark("d2d");
            let faces = bo_dwrite::FaceCache::new()?;
            mem_mark("dwrite");
            Ok(Self {
                d3d,
                factory,
                _device: device,
                context,
                driver,
                faces: RefCell::new(faces),
                text: RefCell::new(TextRendering::System),
                monitor: Cell::new(0),
                pixel_geometry: Cell::new(None),
                text_params: RefCell::new(None),
                ui_layouts: RefCell::new(std::collections::HashMap::new()),
                ui_geoms: RefCell::new(std::collections::HashMap::new()),
                ui_formats: RefCell::new(std::collections::HashMap::new()),
                ui_params: RefCell::new(None),
                ui_brush: RefCell::new(None),
                ui_stroke: RefCell::new(None),
                ui_layers: RefCell::new(std::collections::HashMap::new()),
                ui_layer_target: RefCell::new(None),
                _thread_bound: PhantomData,
            })
        }
    }
}

/// `BO_READER_MEMSTEPS=<file>`: log a device creation step ("<ms since 1970> <step>") and wait
/// 2 s, so an outside sampler can attribute private bytes (BlueReader round 8).
fn mem_mark(step: &str) {
    let Ok(path) = std::env::var("BO_READER_MEMSTEPS") else {
        return;
    };
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        use std::io::Write as _;
        let _ = writeln!(f, "{ms} {step}");
    }
    std::thread::sleep(std::time::Duration::from_secs(2));
}
