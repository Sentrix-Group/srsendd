//! Nearby, as in the app: the Receive screen shows this computer to senders on
//! the same network, and the Nearby screen of a sender lists the receivers
//! there. All of it is `srsendd_core::nearby`.

use std::path::PathBuf;

use srsendd_core::nearby::{self, Device, PairSecret};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use super::trusted::{self, Trusted};

// ---- the receiver

pub enum Near {
    /// Senders on the network see this computer now.
    Visible,
    /// A sender asked: the code to compare.
    Code(String),
    /// A trusted device proved itself and has not sent yet: its stored name.
    /// No code is shown for it.
    Known(String),
    /// The sender handed its ticket over: it said the codes are the same, or
    /// it proved to be the trusted device `from`.
    Ticket {
        ticket: String,
        from: Option<Trusted>,
        /// What to store if the person trusts the sender.
        secret: Option<PairSecret>,
    },
    /// The sender said no, went away or took too long. True when this was
    /// one code too many: for a while no new one is shown.
    Ended(bool),
    /// Devices asked and left with no code shown: for a while no new one is.
    Quiet,
}

/// Announces `name` until the task is aborted. Without a network it says
/// nothing. `dir` has the list of trusted devices.
pub fn show(name: String, dir: Option<PathBuf>) -> (mpsc::UnboundedReceiver<Near>, JoinHandle<()>) {
    let (say, said) = mpsc::unbounded_channel();
    let task = tokio::spawn(async move {
        loop {
            let known = dir.as_deref().map(trusted::load).unwrap_or_default();
            let Ok(mut seen) = nearby::visible_knowing(&name, None, trusted::secrets(&known)).await
            else {
                return;
            };
            let _ = say.send(Near::Visible);
            let hush = seen.hush();
            loop {
                let asked = tokio::select! {
                    _ = hush.began() => {
                        let _ = say.send(Near::Quiet);
                        continue;
                    }
                    asked = seen.asked() => asked,
                };
                let Some(asked) = asked else {
                    return;
                };
                let from = asked.known.and_then(|at| known.get(at));
                if let Some(d) = from.filter(|d| trusted::again(dir.as_deref(), d).is_some()) {
                    let _ = say.send(Near::Known(d.shown().to_string()));
                }
                if asked.known.is_none() {
                    let _ = say.send(Near::Code(asked.code.clone()));
                } else if from.is_none_or(|d| trusted::again(dir.as_deref(), d).is_none()) {
                    // Removed since this began, by another srsendd: begin again without it.
                    drop(asked);
                    break;
                }
                let said = match asked.ticket_and_secret().await {
                    Ok((ticket, secret)) => Near::Ticket {
                        ticket,
                        from: from.cloned(),
                        secret,
                    },
                    Err(_) => Near::Ended(seen.quiet().is_some()),
                };
                let _ = say.send(said);
            }
            seen.close().await;
        }
    });
    (said, task)
}

// ---- the sender

/// What the search is asked to do. A request has a number, so that the answer
/// to one that was left is not taken for the next.
pub enum Say {
    Ask(u64, String),
    /// The codes are the same, or it is the trusted device: the ticket to hand over.
    Same(u64, String),
    /// Not the same, or the person went back.
    Drop,
}

pub enum Found {
    List(Vec<Device>),
    /// The code to compare.
    Code(u64, String),
    /// It proved to be this trusted device.
    Known(u64, Trusted),
    /// The ticket arrived. The secret is there to store if the person trusts it.
    Sent(u64, Option<PairSecret>),
    /// It did not work.
    Ended(u64),
    /// The search itself ended, for example without a network.
    Closed,
}

/// Looks for receivers until the other end of the orders is dropped.
pub fn find(dir: Option<PathBuf>) -> (mpsc::UnboundedReceiver<Found>, mpsc::UnboundedSender<Say>) {
    let (say, said) = mpsc::unbounded_channel();
    let (order, orders) = mpsc::unbounded_channel();
    tokio::spawn(search(dir, say, orders));
    (said, order)
}

async fn search(
    dir: Option<PathBuf>,
    say: mpsc::UnboundedSender<Found>,
    mut orders: mpsc::UnboundedReceiver<Say>,
) {
    'again: loop {
        let known = dir.as_deref().map(trusted::load).unwrap_or_default();
        let Ok(mut finder) = nearby::finder_knowing(None, trusted::secrets(&known)).await else {
            let _ = say.send(Found::Closed);
            return;
        };
        // The device that was asked, until the person has answered.
        let mut open = None;
        // An order that came while another one was carried out.
        let mut next = None;
        loop {
            let order = match next.take() {
                Some(order) => Some(order),
                None => tokio::select! {
                    list = finder.changed() => {
                        let Some(list) = list else {
                            let _ = say.send(Found::Closed);
                            return;
                        };
                        let _ = say.send(Found::List(list));
                        continue;
                    }
                    order = orders.recv() => order,
                },
            };
            let answer = match order {
                None => break,
                Some(Say::Drop) => {
                    open = None;
                    continue;
                }
                Some(Say::Ask(turn, id)) => {
                    open = None;
                    let asked = tokio::select! {
                        asked = finder.ask(&id) => asked,
                        // The person went back, or left the screen.
                        order = orders.recv() => match order {
                            None => break,
                            order => { next = order; continue }
                        },
                    };
                    match asked {
                        Err(_) => Found::Ended(turn),
                        Ok(code) => match code.known {
                            None => {
                                let shown = code.code.clone();
                                open = Some(code);
                                Found::Code(turn, shown)
                            }
                            Some(at) => {
                                let device = known.get(at);
                                let now = device.and_then(|d| trusted::again(dir.as_deref(), d));
                                let Some(device) = now else {
                                    // Removed since this began: begin again without it.
                                    drop(code);
                                    finder.close().await;
                                    let _ = say.send(Found::Ended(turn));
                                    let _ = say.send(Found::List(Vec::new()));
                                    continue 'again;
                                };
                                open = Some(code);
                                Found::Known(turn, device)
                            }
                        },
                    }
                }
                Some(Say::Same(turn, ticket)) => {
                    let Some(code) = open.take() else {
                        let _ = say.send(Found::Ended(turn));
                        continue;
                    };
                    let sent = tokio::select! {
                        sent = code.confirm_and_secret(&ticket) => sent,
                        order = orders.recv() => match order {
                            None => break,
                            order => { next = order; continue }
                        },
                    };
                    match sent {
                        Ok(secret) => Found::Sent(turn, secret),
                        Err(_) => Found::Ended(turn),
                    }
                }
            };
            let _ = say.send(answer);
        }
        drop(open);
        finder.close().await;
        return;
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use super::*;

    // Made up: it has the form of a ticket and is nobody's.
    const TICKET: &str = "srs2endpointabcdefghijklmnopqrstuvwxyz234567";

    async fn soon<T>(what: impl Future<Output = Option<T>>) -> T {
        tokio::time::timeout(Duration::from_secs(30), what)
            .await
            .expect("nothing came")
            .expect("it ended")
    }

    /// A receiver and a sender that starts to look for it.
    struct Two {
        near: mpsc::UnboundedReceiver<Near>,
        task: JoinHandle<()>,
        found: mpsc::UnboundedReceiver<Found>,
        orders: mpsc::UnboundedSender<Say>,
        name: String,
    }

    impl Two {
        async fn start(name: &str, receiver: &Path, sender: &Path) -> Self {
            // Other tests announce themselves on this network too.
            let name = format!("{name} {}", std::process::id());
            let (mut near, task) = show(name.clone(), Some(receiver.into()));
            assert!(matches!(soon(near.recv()).await, Near::Visible));
            let (found, orders) = find(Some(sender.into()));
            Self {
                near,
                task,
                found,
                orders,
                name,
            }
        }

        async fn ask(&mut self, turn: u64) -> Found {
            let id = loop {
                if let Found::List(list) = soon(self.found.recv()).await
                    && let Some(d) = list.iter().find(|d| d.name == self.name)
                {
                    break d.id.clone();
                }
            };
            self.orders.send(Say::Ask(turn, id)).unwrap();
            self.answer().await
        }

        async fn answer(&mut self) -> Found {
            loop {
                match soon(self.found.recv()).await {
                    Found::List(_) => {}
                    other => return other,
                }
            }
        }

        fn same(&self, turn: u64) {
            self.orders.send(Say::Same(turn, TICKET.into())).unwrap();
        }

        fn stop(self) {
            self.task.abort();
        }
    }

    #[tokio::test]
    async fn nearby_asks_for_the_code_once_and_again_after_a_removal() {
        let dir = std::env::temp_dir().join(format!("srsendd-near-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (r, s) = (dir.join("receiver"), dir.join("sender"));

        // A new pair: one code, and nothing goes over before "same".
        let mut two = Two::start("New", &r, &s).await;
        let Found::Code(1, code) = two.ask(1).await else {
            panic!("no code");
        };
        let Near::Code(theirs) = soon(two.near.recv()).await else {
            panic!("no code at the receiver");
        };
        assert_eq!(code, theirs);
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(
            two.near.try_recv().is_err(),
            "something came before the answer"
        );
        two.same(1);
        let Found::Sent(1, Some(secret)) = two.answer().await else {
            panic!("not sent");
        };
        trusted::add(&s, "The receiver", secret, None).unwrap();
        let Near::Ticket {
            ticket,
            from,
            secret,
        } = soon(two.near.recv()).await
        else {
            panic!("no ticket");
        };
        assert!(
            ticket == TICKET && from.is_none(),
            "another ticket, or known"
        );
        trusted::add(&r, "The sender", secret.unwrap(), None).unwrap();
        two.stop();

        // The same pair again, with new ids: no code on either side.
        let mut two = Two::start("Again", &r, &s).await;
        let Found::Known(1, device) = two.ask(1).await else {
            panic!("not known");
        };
        assert_eq!(device.name, "The receiver");
        two.same(1);
        assert!(matches!(two.answer().await, Found::Sent(1, None)));
        // The screen hears whom it waits for, by the stored name, and no code.
        let Near::Known(waiting) = soon(two.near.recv()).await else {
            panic!("a code was shown to a known pair");
        };
        assert_eq!(waiting, "The sender");
        let Near::Ticket { from, secret, .. } = soon(two.near.recv()).await else {
            panic!("no ticket from a known pair");
        };
        assert_eq!(from.unwrap().name, "The sender");
        assert!(secret.is_none(), "a known pair keeps its secret");
        two.stop();

        // Removed at the receiver while it is shown: the ticket is not taken,
        // and then the code is asked again.
        let mut two = Two::start("Gone", &r, &s).await;
        trusted::remove(&r, &trusted::load(&r)[0]).unwrap();
        assert!(matches!(two.ask(1).await, Found::Known(1, _)));
        two.same(1);
        assert!(matches!(two.answer().await, Found::Ended(1)));
        assert!(matches!(soon(two.near.recv()).await, Near::Visible));
        two.orders.send(Say::Drop).unwrap();
        drop(two.orders);
        (two.found, two.orders) = find(Some(s.clone()));
        // The one from before may still be on the list for a moment.
        let mut turn = 1;
        loop {
            turn += 1;
            match two.ask(turn).await {
                Found::Code(..) => break,
                _ if turn < 4 => {
                    drop(two.orders);
                    (two.found, two.orders) = find(Some(s.clone()));
                }
                _ => panic!("no code after the removal"),
            }
        }
        assert!(matches!(soon(two.near.recv()).await, Near::Code(_)));
        // "Different": the receiver gets nothing.
        two.orders.send(Say::Drop).unwrap();
        assert!(matches!(soon(two.near.recv()).await, Near::Ended(_)));
        two.stop();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
