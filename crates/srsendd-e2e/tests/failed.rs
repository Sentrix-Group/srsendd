//! What a sender says when its receiver could not write.

mod common;

use std::time::Duration;

use common::{Sandbox, dial, sender};
/// A receiver that cannot write (a full disk) stops the data stream and closes as
/// "failed". The sender names that, not a broken connection.
#[tokio::test(flavor = "multi_thread")]
async fn a_receiver_that_fails_to_write_is_named_as_failed_by_the_sender() {
    let s = Sandbox::new("failed");
    let src = s.file("src/a.bin", 30_000_000);
    let (send, ticket) = sender(&s, &[src.as_os_str()]);
    let (_endpoint, mut session) = dial(&ticket, false).await;
    let (_, mut stream) = session.accept_all().await;
    let _ = stream.read_chunk(1 << 20).await.unwrap();
    stream.stop(0u32.into()).unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    session.conn.close(2u32.into(), b"");
    send.wait_for("the other side reported a failure");
    assert!(
        !send.output().contains("sending stopped by peer"),
        "{}",
        send.output()
    );
}
