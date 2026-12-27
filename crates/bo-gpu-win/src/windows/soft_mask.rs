//! Masks of the slide show's soft-edged transitions: what is drawn between
//! [`Frame::push_mask`] and [`Frame::pop_mask`] shows as strongly as a small grid of
//! opacities, stretched smoothly over a rectangle, says.
use super::{Device, Frame};
use std::mem::ManuallyDrop;
use windows::core::Interface;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Brush, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_BRUSH_PROPERTIES1,
    D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_PROPERTIES1, D2D1_BRUSH_PROPERTIES,
    D2D1_EXTEND_MODE_CLAMP, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_LAYER_OPTIONS1_NONE,
    D2D1_LAYER_PARAMETERS1,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows_numerics::Matrix3x2;

impl Device {
    /// A brush showing the `cols` × `rows` opacities stretched over `rect`.
    fn mask_brush(
        &self,
        rect: [f32; 4],
        cols: u32,
        rows: u32,
        alpha: &[u8],
    ) -> Result<ID2D1Brush, String> {
        if cols == 0 || rows == 0 || cols > 4096 || rows > 4096 {
            return Err("mask too large or empty".into());
        }
        if alpha.len() < (cols * rows) as usize {
            return Err("mask data too short".into());
        }
        let pixels: Vec<u8> = alpha.iter().flat_map(|a| [*a; 4]).collect();
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
            ..Default::default()
        };
        let brush_props = D2D1_BITMAP_BRUSH_PROPERTIES1 {
            extendModeX: D2D1_EXTEND_MODE_CLAMP,
            extendModeY: D2D1_EXTEND_MODE_CLAMP,
            interpolationMode: D2D1_INTERPOLATION_MODE_LINEAR,
        };
        let place = D2D1_BRUSH_PROPERTIES {
            opacity: 1.0,
            transform: Matrix3x2 {
                M11: rect[2] / cols as f32,
                M12: 0.0,
                M21: 0.0,
                M22: rect[3] / rows as f32,
                M31: rect[0],
                M32: rect[1],
            },
        };
        // SAFETY: the pixel buffer holds `rows` rows of `cols * 4` bytes and lives for the
        // call, which copies it; the brush keeps its own reference to the bitmap.
        unsafe {
            let bitmap = self
                .context
                .CreateBitmap(
                    D2D_SIZE_U {
                        width: cols,
                        height: rows,
                    },
                    Some(pixels.as_ptr().cast()),
                    cols * 4,
                    &props,
                )
                .map_err(|e| e.to_string())?;
            self.context
                .CreateBitmapBrush(&bitmap, Some(&brush_props), Some(&place))
                .map_err(|e| e.to_string())?
                .cast()
                .map_err(|e| e.to_string())
        }
    }
}

impl Frame<'_> {
    /// Show what follows, until [`Frame::pop_mask`], through `cols` × `rows` opacities
    /// stretched over `rect` (device pixels). `false`: no mask was set.
    #[must_use]
    pub fn push_mask(&self, rect: [f32; 4], cols: u32, rows: u32, alpha: &[u8]) -> bool {
        let Ok(brush) = self.device.mask_brush(rect, cols, rows, alpha) else {
            return false;
        };
        let mut params = D2D1_LAYER_PARAMETERS1 {
            contentBounds: D2D_RECT_F {
                left: rect[0],
                top: rect[1],
                right: rect[0] + rect[2],
                bottom: rect[1] + rect[3],
            },
            geometricMask: ManuallyDrop::new(None),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: 1.0,
            opacityBrush: ManuallyDrop::new(Some(brush)),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        // SAFETY: inside BeginDraw/EndDraw; Direct2D adds its own reference to the brush, ours
        // is released right after; the caller pairs the layer with `pop_mask`.
        unsafe {
            self.device.context.PushLayer(&params, None);
            ManuallyDrop::drop(&mut params.opacityBrush);
        }
        true
    }

    /// End the last [`Frame::push_mask`].
    pub fn pop_mask(&self) {
        // SAFETY: paired with a successful `push_mask` in the same frame.
        unsafe { self.device.context.PopLayer() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bo_render::Rgba;
    use windows::Win32::Graphics::Direct2D::{
        ID2D1Image, D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_CPU_READ,
        D2D1_BITMAP_OPTIONS_TARGET, D2D1_MAP_OPTIONS_READ,
    };

    // White through a mask that grows from left to right, over black: a smooth grey ramp
    // inside the rectangle, nothing outside it, and drawing after the mask is whole again.
    #[test]
    fn a_mask_is_stretched_smoothly_over_its_rectangle() {
        let device = Device::new().expect("Direct2D hardware or WARP");
        let size = D2D_SIZE_U {
            width: 100,
            height: 20,
        };
        let props = |options| D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: options,
            ..Default::default()
        };
        // SAFETY: the bitmaps and context are owned; the mapped row is read before Unmap.
        let row: Vec<u8> = unsafe {
            let target = device
                .context
                .CreateBitmap(size, None, 0, &props(D2D1_BITMAP_OPTIONS_TARGET))
                .unwrap();
            device.context.SetTarget(&target);
            device.context.BeginDraw();
            device.context.SetTransform(&Matrix3x2::identity());
            let frame = Frame::on(&device);
            frame.clear(Rgba(0, 0, 0, 255));
            assert!(!frame.push_mask([0.0; 4], 4, 1, &[0]));
            assert!(frame.push_mask([10.0, 0.0, 80.0, 20.0], 4, 1, &[0, 85, 170, 255]));
            frame.fill_rect(0.0, 0.0, 100.0, 20.0, Rgba(255, 255, 255, 255));
            frame.pop_mask();
            frame.fill_rect(95.0, 0.0, 5.0, 20.0, Rgba(255, 255, 255, 255));
            device.context.EndDraw(None, None).unwrap();
            device.context.SetTarget(None::<&ID2D1Image>);
            let read = device
                .context
                .CreateBitmap(
                    size,
                    None,
                    0,
                    &props(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW),
                )
                .unwrap();
            read.CopyFromBitmap(None, &target, None).unwrap();
            let mapped = read.Map(D2D1_MAP_OPTIONS_READ).unwrap();
            let bits = std::slice::from_raw_parts(mapped.bits, 400);
            let row = bits.iter().step_by(4).copied().collect();
            read.Unmap().unwrap();
            row
        };
        assert_eq!((row[5], row[93], row[97]), (0, 0, 255));
        assert!(row[12] < 3 && row[87] > 252, "{row:?}");
        assert!(row[49].abs_diff(126) < 4, "{row:?}");
        assert!(row[10..90]
            .windows(2)
            .all(|w| w[0] <= w[1] && w[1] - w[0] < 8));
    }
}
