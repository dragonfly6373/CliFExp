use clifexp_platform::browser::open_url;
use crossbeam_channel::Sender;

use crate::event::{AppEvent, CancelToken, Effect, EffectHandler};

pub struct OpenUrlHandler;

impl EffectHandler<Effect, AppEvent> for OpenUrlHandler {
    fn handle(&self, effect: &Effect, _cancel: &CancelToken, tx: &Sender<AppEvent>) -> bool {
        let Effect::OpenUrl(url) = effect else {
            return false;
        };
        let result = open_url(url).map_err(|err| err.to_string());
        let _ = tx.send(AppEvent::UrlOpened {
            url: url.clone(),
            result,
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_non_web_address_is_refused_without_launching() {
        let (tx, rx) = crossbeam_channel::unbounded();
        let effect = Effect::OpenUrl("file:///etc/hosts".to_owned());
        assert!(OpenUrlHandler.handle(&effect, &CancelToken::new(), &tx));
        let Ok(AppEvent::UrlOpened { url, result }) = rx.try_recv() else {
            panic!("expected UrlOpened");
        };
        assert_eq!(url, "file:///etc/hosts");
        assert!(result.is_err());
    }
}
