use super::{extensions::{Renderer, Slot}, *};

pub static PC: Renderer = Renderer {
    regulate: Some(View::pc_home_regulate),
    zoom: Some(View::pc_zoom_label),
    countdown: Some(View::pc_tick_countdown),
    mesh: Some(crate::chassis::MODEL),
    sensors: Some(crate::cooling::SENSOR_IMAGES),
    ..Renderer::new(Slot::Pc, |ui, app, _| match app.prompt {
        Some(Prompt::Fan) => ui.confirm_fan(&app.cooling),
        Some(Prompt::Service(op)) => ui.confirm_service(op),
        _ if app.cooling.inspecting() => ui.inspection(app),
        _ => ui.console(app),
    })
};
