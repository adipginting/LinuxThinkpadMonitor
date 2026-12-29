//! Optional session tray with callbacks into the GPUI thread.
use crate::ui::Track;
use gpui::App;
use thinkutils_lib::settings;

pub struct Tray {
    pub(crate) track: Track,
}
impl ksni::Tray for Tray {
    fn id(&self) -> String {
        format!("{}.native", settings::APP_ID)
    }
    fn title(&self) -> String {
        "ThinkUtils".into()
    }
    fn icon_name(&self) -> String {
        "computer".into()
    }
    fn activate(&mut self, _: i32, _: i32, _: Option<String>) {
        let _ = self.track.0.send(crate::ui::TrayAction::Show);
    }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::*;
        let show = self.track.clone();
        let quit = self.track.clone();
        vec![
            StandardItem {
                label: "Show ThinkUtils".into(),
                activate: Box::new(move |_, _| {
                    let _ = show.0.send(crate::ui::TrayAction::Show);
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Quit".into(),
                icon_name: "application-exit".into(),
                activate: Box::new(move |_, _| {
                    let _ = quit.0.send(crate::ui::TrayAction::Quit);
                }),
                ..Default::default()
            }
            .into(),
        ]
    }
}

pub fn start(cx: &App) -> Option<ksni::blocking::Handle<Tray>> {
    let track = Track::global_weak(cx)?;
    let (tx, mut rx) = tokio::sync::oneshot::channel();
    std::thread::Builder::new()
        .name("thinkutils-tray".into())
        .spawn(move || {
            use ksni::blocking::TrayMethods;
            let _ = tx.send(Tray { track }.spawn());
        })
        .ok()?;
    rx.try_recv().ok().and_then(Result::ok)
}
