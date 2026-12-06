//! The phone remote: what a phone asks for, and the stage's picture and
//! the computer's sound the phones are sent.

use std::sync::Arc;

use iced::futures::{SinkExt, Stream, StreamExt};
use iced::{Task, window};

use crate::run::before;
use crate::{App, Message, Shared, in_thread, log, phone};

/// The phone remote: what a phone asks for, and what the phones are sent.
#[derive(Debug, Clone)]
pub(crate) enum RemoteMsg {
    /// A phone asked for something through the remote.
    Command(lantern_remote::Command),
    /// Time to take a picture of the stage for the phones showing it.
    Snap,
    /// The picture, as a JPEG, or why there is none.
    Snapped(Result<Arc<Vec<u8>>, String>),
    /// Time to ask how the computer's sound stands, for the phones.
    HearSound,
    /// How the computer's sound stands, or why it couldn't be changed.
    Heard(Result<Option<before::Sound>, String>),
}

impl App {
    pub(crate) fn handle_remote(&mut self, message: RemoteMsg) -> Task<Message> {
        match message {
            RemoteMsg::Command(command) => return self.remote_command(command),
            RemoteMsg::Snap => {
                // With the stage closed there is no picture to send.
                let Some(stage) = self.windows.stage else {
                    return Task::none();
                };
                return window::screenshot(stage).then(|shot| {
                    Task::perform(
                        in_thread(move || {
                            phone::picture(&shot.rgba, shot.size.width, shot.size.height)
                                .map(Arc::new)
                        }),
                        |jpeg| Message::Remote(RemoteMsg::Snapped(jpeg)),
                    )
                });
            }
            RemoteMsg::Snapped(Ok(jpeg)) => {
                if let Some(remote) = &self.phone.remote {
                    remote.set_picture(jpeg.to_vec());
                }
            }
            RemoteMsg::Snapped(Err(err)) => log(format!("remote: no picture: {err}")),
            RemoteMsg::HearSound => {
                return Task::perform(in_thread(|| Ok(before::sound())), |sound| {
                    Message::Remote(RemoteMsg::Heard(sound))
                });
            }
            RemoteMsg::Heard(Ok(sound)) => self.phone.sound = sound,
            RemoteMsg::Heard(Err(err)) => log(format!("remote: sound: {err}")),
        }
        Task::none()
    }
}

/// Runs the script on its own thread, since its commands block (`wait`,
/// `shot`). Reports each command and the end.
/// What phones send through the remote, as messages.
pub(crate) fn remote_feed(inbox: &Shared<phone::Inbox>) -> impl Stream<Item = Message> + use<> {
    let commands = inbox.0.take();
    iced::stream::channel(64, async move |mut out| {
        let Some(mut commands) = commands else {
            return;
        };
        while let Some(command) = commands.next().await {
            if out
                .send(Message::Remote(RemoteMsg::Command(command)))
                .await
                .is_err()
            {
                break;
            }
        }
    })
}
