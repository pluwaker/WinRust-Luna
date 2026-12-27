//! Luna M3 desktop widget host, layered renderers, and edit-mode overlay surface.

mod host;
mod host_notes;
mod host_wnd;
mod render_a;
mod render_b;
mod state;
mod surface;
mod surface_text;

#[allow(unused_imports)]
pub(crate) use host::{
    EditEvent, EditHandler, active_page, hit_widget_at, invalidate_id, is_compact,
    on_destroy, refresh_photos, reload_weather, reposition, set_active_page,
    set_edit_handler, set_timer_done_handler, set_weather_setup_handler, sync,
    widget_rect_for,
};
#[allow(unused_imports)]
pub(crate) use host_wnd::is_fullscreen_cover;
