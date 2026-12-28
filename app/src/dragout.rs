//! Dragging the program itself out of the window (as a file), so it can be
//! dropped straight into a list in System Settings → Privacy & Security.
//! egui/winit can only receive drops, so on macOS this starts a native
//! AppKit dragging session with the .app bundle's file URL.

use std::path::Path;

mod mac {
    use objc2::rc::Retained;
    use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
    use objc2::{define_class, msg_send, AllocAnyThread, MainThreadMarker, MainThreadOnly};
    use objc2_app_kit::{
        NSApplication, NSDragOperation, NSDraggingContext, NSDraggingItem, NSDraggingSession, NSDraggingSource,
        NSEvent, NSEventModifierFlags, NSEventType, NSWorkspace,
    };
    use objc2_foundation::{NSArray, NSPoint, NSProcessInfo, NSRect, NSSize, NSString, NSURL};
    use std::cell::RefCell;

    define_class!(
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "FigaroDragSource"]
        struct DragSource;

        unsafe impl NSObjectProtocol for DragSource {}

        unsafe impl NSDraggingSource for DragSource {
            #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
            fn operation_mask(&self, _session: &NSDraggingSession, _ctx: NSDraggingContext) -> NSDragOperation {
                NSDragOperation::Copy | NSDragOperation::Link | NSDragOperation::Generic
            }
        }
    );

    impl DragSource {
        fn new(mtm: MainThreadMarker) -> Retained<Self> {
            let this = Self::alloc(mtm).set_ivars(());
            unsafe { msg_send![super(this), init] }
        }
    }

    thread_local! {
        // The session does not own its source; keep it alive for the app's lifetime.
        static SOURCE: RefCell<Option<Retained<DragSource>>> = const { RefCell::new(None) };
    }

    pub fn begin(path: &str) -> bool {
        let Some(mtm) = MainThreadMarker::new() else { return false };
        let app = NSApplication::sharedApplication(mtm);
        // The plate can live in any of our windows (main or the permission helper):
        // take the one under the pointer.
        let mouse = NSEvent::mouseLocation();
        let under = app.windows().iter().find(|w| {
            let f = w.frame();
            w.isVisible()
                && mouse.x >= f.origin.x
                && mouse.x <= f.origin.x + f.size.width
                && mouse.y >= f.origin.y
                && mouse.y <= f.origin.y + f.size.height
        });
        let window = under.or_else(|| app.keyWindow()).or_else(|| app.mainWindow());
        let Some(window) = window else { return false };
        let Some(view) = window.contentView() else { return false };

        let ns_path = NSString::from_str(path);
        let url = NSURL::fileURLWithPath(&ns_path);
        let item = NSDraggingItem::initWithPasteboardWriter(NSDraggingItem::alloc(), ProtocolObject::from_ref(&*url));
        let icon = NSWorkspace::sharedWorkspace().iconForFile(&ns_path);

        let in_window = window.mouseLocationOutsideOfEventStream();
        let in_view = view.convertPoint_fromView(in_window, None);
        let frame = NSRect::new(NSPoint::new(in_view.x - 32.0, in_view.y - 32.0), NSSize::new(64.0, 64.0));
        unsafe { item.setDraggingFrame_contents(frame, Some(&icon)) };

        // AppKit needs a mouse event to anchor the session. The current one is
        // used when it is a press or drag; otherwise an equivalent drag event is made.
        let event = app
            .currentEvent()
            .filter(|e| matches!(e.r#type(), NSEventType::LeftMouseDown | NSEventType::LeftMouseDragged))
            .or_else(|| {
                NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
                    NSEventType::LeftMouseDragged,
                    in_window,
                    NSEventModifierFlags::empty(),
                    NSProcessInfo::processInfo().systemUptime(),
                    window.windowNumber(),
                    None,
                    0,
                    1,
                    1.0,
                )
            });
        let Some(event) = event else { return false };

        let source = SOURCE.with(|s| s.borrow_mut().get_or_insert_with(|| DragSource::new(mtm)).clone());
        let items = NSArray::from_retained_slice(&[item]);
        let _session = view.beginDraggingSessionWithItems_event_source(&items, &event, ProtocolObject::from_ref(&*source));
        true
    }
}

/// Starts dragging `path` (normally the running .app) out of the window.
/// Call from the UI thread while the left mouse button is held.
pub fn begin(path: &Path) -> bool {
    mac::begin(&path.to_string_lossy())
}
