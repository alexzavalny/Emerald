use objc2::MainThreadOnly;
use objc2_app_kit::*;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// Puts a native blur behind the whole window. It shows only where the app paints transparently.
pub fn install(window: &impl HasWindowHandle) {
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return;
    };
    // SAFETY: the handle borrows a live NSView, and eframe creates the app on the main thread.
    let view = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
    // SAFETY: the superview is retained for as long as it is used here.
    let Some(parent) = (unsafe { view.superview() }) else {
        return;
    };
    let blur = NSVisualEffectView::new(view.mtm());
    blur.setFrame(view.frame());
    blur.setAutoresizingMask(
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
    );
    blur.setMaterial(NSVisualEffectMaterial::Sidebar);
    blur.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    // The app is always dark, whatever the system theme.
    // SAFETY: AppKit defines this constant.
    let dark = NSAppearance::appearanceNamed(unsafe { NSAppearanceNameVibrantDark });
    blur.setAppearance(dark.as_deref());
    // A subview would cover the OpenGL content, so the blur goes behind it as a sibling.
    parent.addSubview_positioned_relativeTo(&blur, NSWindowOrderingMode::Below, Some(view));
}

/// The system's Reduce Motion setting.
pub fn reduce_motion() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}
