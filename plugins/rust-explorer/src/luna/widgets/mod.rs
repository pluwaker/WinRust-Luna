//! Luna M3 desktop widget host, layered renderers, and edit-mode overlay surface.

mod backdrop;
mod host;
mod host_anim;
mod host_counters;
mod host_input;
mod host_notes;
mod host_paint;
mod host_stack;
mod host_tip;
mod host_wnd;
mod render_a;
mod render_b;
mod render_custom;
mod render_lyrics;
mod render_m5;
mod render_media;
mod render_notes;
mod render_sys_timer;
mod render_weather;
mod render_weather_icons;
mod render_weather_tiles;
mod state;
mod state_notes;
pub(crate) mod surface;
mod surface_oled;
mod surface_text;
#[cfg(test)]
mod snapshot_test;
#[cfg(test)]
mod snapshot_m5_test;
#[cfg(test)]
mod snapshot_m6_test;

#[allow(unused_imports)]
pub(crate) use host::{
    EditEvent, EditHandler, active_page, hit_widget_at, invalidate_id, is_compact,
    on_destroy, refresh_photo_asset, refresh_photos, reload_media, reload_weather, reposition, reset_timer,
    set_active_page, set_edit_handler, set_lyrics_import_handler,
    set_normal_context_handler, set_photo_pick_handler, set_timer_done_handler,
    set_weather_setup_handler, sync, widget_rect_for,
};
#[allow(unused_imports)]
pub(crate) use host_wnd::{foreground_covers, is_fullscreen_cover, primary_monitor};
