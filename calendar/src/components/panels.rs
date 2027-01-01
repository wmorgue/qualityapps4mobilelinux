//! What comes up over a screen.

use std::panic::Location;

use gpui::{
    AnyElement, App, Bounds, Div, Element, ElementId, GlobalElementId, InspectorElementId,
    LayoutId, Pixels, SharedString, Stateful, Window, div, point, prelude::*, px,
};

use super::look::*;

/// A panel goes on for this much past the edge it came from, so that nothing
/// shows behind it when its spring takes it too far.
const SPARE: f32 = 48.;

/// What darkens the screen behind a panel.
pub fn shade(strength: f32) -> Stateful<Div> {
    div()
        .id("shade")
        .absolute()
        .top(px(0.))
        .left(px(0.))
        .size_full()
        .occlude()
        .bg(c(WELL).opacity(0.6 * strength.clamp(0., 1.)))
}

/// A panel at the bottom edge, over the keyboard if there is one.
pub fn from_below(keyboard: f32) -> Div {
    div()
        .absolute()
        .left(px(0.))
        .bottom(px(-SPARE))
        .w_full()
        .pb(px(32. + keyboard + SPARE))
        .rounded_t(px(28.))
        .bg(c(SHEET))
        .occlude()
}

/// What a panel asks, and in smaller letters what comes of it.
pub fn question(title: impl Into<SharedString>, text: Option<SharedString>) -> Div {
    div()
        .px(px(24.))
        .pt(px(28.))
        .pb(px(24.))
        .flex()
        .flex_col()
        .gap(px(10.))
        .text_center()
        .child(
            div()
                .text_size(px(19.))
                .line_height(px(25.))
                .child(title.into()),
        )
        .children(text.map(|text| {
            div()
                .text_size(px(14.))
                .line_height(px(20.))
                .text_color(c(SOFT))
                // An address can be longer than the screen.
                .line_clamp(6)
                .text_ellipsis()
                .child(text)
        }))
}

/// Two buttons of one width next to each other.
pub fn pair(left: Stateful<Div>, right: Stateful<Div>) -> Div {
    div()
        .px(px(16.))
        .flex()
        .gap(px(8.))
        .child(left.flex_1())
        .child(right.flex_1())
}

/// A panel over the whole screen, `aside` to the right of its place.
pub fn full(aside: f32) -> Div {
    div()
        .absolute()
        .top(px(0.))
        .bottom(px(-SPARE))
        .left(px(aside))
        .right(px(-aside - SPARE))
        .pb(px(SPARE))
        .pr(px(SPARE))
        .bg(c(SHEET))
        .occlude()
}

/// A question over everything else, which `shade` darkens. It has a name
/// because what is beneath may have a shade too.
pub fn over(shade: Stateful<Div>, panel: Div, come: f32) -> Stateful<Div> {
    div()
        .id("over")
        .absolute()
        .top(px(0.))
        .left(px(0.))
        .size_full()
        .child(shade)
        .child(rising(panel, come))
}

/// `panel` on its way up: all below the edge at 0, in its place at 1.
pub fn rising(panel: Div, come: f32) -> Rising {
    let panel = panel.into_any_element();
    Rising { panel, come }
}

/// Only the layout knows how tall a panel is, so it is moved after that.
pub struct Rising {
    panel: AnyElement,
    come: f32,
}

impl Element for Rising {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.panel.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let down = (bounds.size.height - px(SPARE)) * (1. - self.come);
        window.with_element_offset(point(px(0.), down), |window| {
            self.panel.prepaint(window, cx);
        });
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.panel.paint(window, cx);
    }
}
