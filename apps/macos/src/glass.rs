use objc2::{MainThreadMarker, MainThreadOnly};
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
    // A subview would cover the OpenGL content, so the blur goes behind it as a sibling.
    parent.addSubview_positioned_relativeTo(&blur, NSWindowOrderingMode::Below, Some(view));
}

/// Sets the look of the blur and native dialogs. None follows the system.
/// Set on the app, not the window: winit stops reporting system changes for a window with its own look.
pub fn set_theme(light: Option<bool>) {
    let Some(main) = MainThreadMarker::new() else {
        return;
    };
    let look = light.and_then(|light| {
        // SAFETY: AppKit defines these constants.
        NSAppearance::appearanceNamed(unsafe {
            if light {
                NSAppearanceNameAqua
            } else {
                NSAppearanceNameDarkAqua
            }
        })
    });
    NSApplication::sharedApplication(main).setAppearance(look.as_deref());
}

/// The system's Reduce Motion setting.
pub fn reduce_motion() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}
