//! Shapes the compositor cannot make from rectangles and ellipses: a Direct2D path handed over as a
//! `CompositionPath`.
use crate::gfx::Gfx;
use windows::core::*;
use windows::Graphics::{IGeometrySource2D, IGeometrySource2D_Impl};
use windows::Win32::Foundation::E_NOTIMPL;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::System::WinRT::Graphics::Direct2D::*;
use windows::UI::Composition::CompositionPath;
use windows_numerics::Vector2;

#[implement(IGeometrySource2D, IGeometrySource2DInterop)]
struct Source(ID2D1Geometry);

impl IGeometrySource2D_Impl for Source_Impl {}
impl IGeometrySource2DInterop_Impl for Source_Impl {
    fn GetGeometry(&self) -> Result<ID2D1Geometry> {
        Ok(self.0.clone())
    }
    fn TryGetGeometryUsingFactory(&self, _: Ref<ID2D1Factory>) -> Result<ID2D1Geometry> {
        Err(E_NOTIMPL.into())
    }
}

/// The inward curve where a notch meets the edge, in a square of side 1. `corner` is the corner of the square
/// that is filled: the one touching both the edge and the side of the notch. The curve is a quarter circle
/// around the opposite corner.
pub fn fillet(gfx: &Gfx, corner: (bool, bool)) -> Result<CompositionPath> {
    let (sx, sy) = (corner.0 as u8 as f32, corner.1 as u8 as f32);
    let p = |x: f32, y: f32| Vector2 { X: x, Y: y };
    // Seen on screen (y down), the way round from one end to the other turns with the corner.
    let sweep = if corner.0 != corner.1 { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_CLOCKWISE };
    // SAFETY: a path geometry made, filled and closed here; nothing else holds it until it is handed over.
    let g = unsafe {
        let g = gfx.factory.CreatePathGeometry()?;
        let s = g.Open()?;
        s.BeginFigure(p(sx, sy), D2D1_FIGURE_BEGIN_FILLED);
        s.AddLine(p(sx, 1.0 - sy));
        s.AddArc(&D2D1_ARC_SEGMENT { point: p(1.0 - sx, sy), size: D2D_SIZE_F { width: 1.0, height: 1.0 }, rotationAngle: 0.0, sweepDirection: sweep, arcSize: D2D1_ARC_SIZE_SMALL });
        s.EndFigure(D2D1_FIGURE_END_CLOSED);
        s.Close()?;
        g
    };
    let src: IGeometrySource2D = Source(g.cast()?).into();
    CompositionPath::Create(&src)
}
