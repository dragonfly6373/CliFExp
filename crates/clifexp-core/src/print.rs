use std::sync::Arc;

use clifexp_platform::print::PrintService;
use crossbeam_channel::Sender;

use crate::event::{AppEvent, CancelToken, Effect, EffectHandler};

pub struct PrintHandler {
    service: Arc<dyn PrintService>,
}

impl PrintHandler {
    #[must_use]
    pub fn new(service: Arc<dyn PrintService>) -> Self {
        Self { service }
    }
}

impl EffectHandler<Effect, AppEvent> for PrintHandler {
    fn handle(&self, effect: &Effect, cancel: &CancelToken, tx: &Sender<AppEvent>) -> bool {
        match effect {
            Effect::ProbePrintService => {
                if cancel.is_cancelled() {
                    return true;
                }
                let result = self.service.availability().map_err(str::to_owned);
                let _ = tx.send(AppEvent::PrintAvailability(result));
                true
            }
            Effect::PrintViaPortal { path, title } => {
                if cancel.is_cancelled() {
                    return true;
                }
                let result = self.service.print_via_portal(path, title);
                let _ = tx.send(AppEvent::PrintFinished {
                    path: path.clone(),
                    title: title.clone(),
                    via_portal: true,
                    result,
                });
                true
            }
            Effect::ListPrinters { path, title } => {
                if cancel.is_cancelled() {
                    return true;
                }
                let result = self.service.list_printers();
                let _ = tx.send(AppEvent::PrintersListed {
                    path: path.clone(),
                    title: title.clone(),
                    result,
                });
                true
            }
            Effect::PrintViaCups { path, title, options } => {
                if cancel.is_cancelled() {
                    return true;
                }
                let result = self.service.print_via_cups(path, title, options);
                let _ = tx.send(AppEvent::PrintFinished {
                    path: path.clone(),
                    title: title.clone(),
                    via_portal: false,
                    result,
                });
                true
            }
            _ => false,
        }
    }
}
