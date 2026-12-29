//! The Receive screen shows this computer to senders on the same network, as
//! the Receive page of the phone does. All of it is `srsendd_core::nearby`.

use tokio::sync::mpsc;
use tokio::task::JoinHandle;

pub enum Near {
    /// Senders on the network see this computer now.
    Visible,
    /// A sender asked: the code to compare.
    Code(String),
    /// The sender said the codes are the same and handed its ticket over.
    Ticket(String),
    /// The sender said no, went away or took too long.
    Ended,
}

/// Announces `name` until the task is aborted. Without a network it says nothing.
pub fn show(name: String) -> (mpsc::UnboundedReceiver<Near>, JoinHandle<()>) {
    let (say, said) = mpsc::unbounded_channel();
    let task = tokio::spawn(async move {
        let Ok(mut seen) = srsendd_core::nearby::visible(&name, None).await else {
            return;
        };
        let _ = say.send(Near::Visible);
        while let Some(asked) = seen.asked().await {
            let _ = say.send(Near::Code(asked.code.clone()));
            let _ = say.send(match asked.ticket().await {
                Ok(ticket) => Near::Ticket(ticket),
                Err(_) => Near::Ended,
            });
        }
    });
    (said, task)
}
