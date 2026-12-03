//! Lock-free `rtrb` command ring for routing controller & UI commands straight to the audio block.

use combine_api::{CommandEnvelope, ControllerCommand, EngineError};
use rtrb::{Consumer, Producer, RingBuffer};

pub type EngineCommand = CommandEnvelope<ControllerCommand>;

pub struct CommandTx(Producer<EngineCommand>);
pub struct CommandRx(Consumer<EngineCommand>);

/// Create a bounded lock-free command ring.
pub fn channel(capacity: usize) -> (CommandTx, CommandRx) {
    let (tx, rx) = RingBuffer::new(capacity.max(16));
    (CommandTx(tx), CommandRx(rx))
}

impl CommandTx {
    /// Push a command without blocking or allocating.
    #[inline]
    pub fn try_send(&mut self, cmd: EngineCommand) -> Result<(), EngineError> {
        self.0.push(cmd).map_err(|_| EngineError::QueueFull)
    }
}

impl CommandRx {
    /// Pop the next pending command on the audio/engine thread.
    #[inline]
    pub fn try_recv(&mut self) -> Option<EngineCommand> {
        self.0.pop().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use combine_api::{CommandSource, DeckId, TimestampNs};

    #[test]
    fn ring_transfers_commands_in_order_and_reports_full() {
        let (mut tx, mut rx) = channel(16);
        for i in 0..16u64 {
            let cmd = CommandEnvelope::new(
                i,
                TimestampNs(i * 1000),
                CommandSource::Controller,
                ControllerCommand::ChannelFader(DeckId::A, i as f32 / 15.0),
            );
            assert_eq!(tx.try_send(cmd), Ok(()));
        }

        let extra = CommandEnvelope::new(
            16,
            TimestampNs(16_000),
            CommandSource::Controller,
            ControllerCommand::PlayToggle(DeckId::A),
        );
        assert_eq!(tx.try_send(extra), Err(EngineError::QueueFull));

        for i in 0..16u64 {
            let got = rx.try_recv().expect("command");
            assert_eq!(got.seq, i);
        }
        assert!(rx.try_recv().is_none());
    }
}
