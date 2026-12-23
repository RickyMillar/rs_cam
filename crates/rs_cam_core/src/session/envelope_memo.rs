//! The session memo of the safe envelope of each toolpath (queue row 6a-2,
//! G-ENVMEMO).
//!
//! One edit asks for the envelope of one op up to four times: the findings
//! and the export walk each read it for the stated point and for the
//! measured placement. An envelope is about 97 % of the time of a
//! diagnosis. This memo is the one owner:
//! `ProjectSession::safe_envelope_held` reads it, and every envelope reader
//! of the session goes through that door.
//!
//! **The key** is [`EnvelopeInput::memo_key`], the text of the value that
//! [`SafeEnvelope::for_cut`] receives. The memo makes both from the same
//! argument, so the key cannot miss an input that the envelope reads.
//!
//! **The size** is at most two entries for each toolpath of the session:
//! one with no run modulation, one with the run modulation of the stored
//! result. A read removes the entries of the deleted toolpaths. A clone of
//! the session starts empty.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use super::ProjectSession;
use crate::dressup::feed_modulation::RunModulation;
use crate::feeds::FeedsError;
use crate::feeds::envelope::{EnvelopeInput, SafeEnvelope};
use crate::ids::ToolpathId;

/// The answer of [`SafeEnvelope::for_cut`], shared with the memo. A refused
/// pairing is an answer too.
pub(crate) type HeldEnvelope = Arc<Result<SafeEnvelope, FeedsError>>;

/// Which of the two envelopes of a toolpath an entry holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Slot {
    /// `RunModulation::Off`: the placement readers.
    Unmodulated,
    /// The run modulation of the stored result: the row readers.
    Run,
}

impl Slot {
    const fn of(modulation: RunModulation) -> Self {
        match modulation {
            RunModulation::Off => Self::Unmodulated,
            RunModulation::Current { .. } | RunModulation::NotRun { .. } => Self::Run,
        }
    }
}

/// One held envelope with the key that it answers.
struct Entry {
    key: String,
    envelope: HeldEnvelope,
}

/// The envelopes of the toolpaths of one session.
#[derive(Default)]
pub(crate) struct EnvelopeMemo {
    entries: Mutex<HashMap<(ToolpathId, Slot), Entry>>,
    builds: AtomicU64,
}

impl Clone for EnvelopeMemo {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl EnvelopeMemo {
    fn lock(&self) -> MutexGuard<'_, HashMap<(ToolpathId, Slot), Entry>> {
        match self.entries.lock() {
            Ok(entries) => entries,
            // An entry is written whole, after its build.
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    /// The envelope of `input` for the toolpath `id`: the held one when its
    /// key is equal, else a new one. `in_session` tells which toolpaths the
    /// session holds; the memo keeps no entry of another toolpath.
    ///
    /// The lock is free while [`SafeEnvelope::for_cut`] runs. Two threads
    /// that miss at the same time each build the same envelope.
    fn get(
        &self,
        id: ToolpathId,
        input: EnvelopeInput<'_>,
        in_session: impl Fn(ToolpathId) -> bool,
    ) -> HeldEnvelope {
        let slot = (id, Slot::of(input.modulation));
        let key = input.memo_key();
        {
            let mut entries = self.lock();
            entries.retain(|(held, _), _| in_session(*held));
            if let Some(entry) = entries.get(&slot)
                && entry.key == key
            {
                return Arc::clone(&entry.envelope);
            }
        }
        let envelope = Arc::new(SafeEnvelope::for_cut(input));
        let _ = self.builds.fetch_add(1, Ordering::Relaxed);
        if in_session(id) {
            let entry = Entry {
                key,
                envelope: Arc::clone(&envelope),
            };
            let _ = self.lock().insert(slot, entry);
        }
        envelope
    }
}

impl ProjectSession {
    /// THE door to the envelope of `tc`: the memo, with `modulation` in the
    /// key. `None` when the toolpath has no tool; the held answer is `Err`
    /// for a refused pairing.
    pub(super) fn safe_envelope_held(
        &self,
        tc: &super::ToolpathConfig,
        modulation: RunModulation,
    ) -> Option<HeldEnvelope> {
        let tool = self.toolpath_tool(tc)?;
        let slots = self.suggest_slots(tc);
        let input = EnvelopeInput {
            operation: &tc.operation,
            tool,
            machine: self.machine(),
            material: &self.stock_config().material,
            lut: crate::feeds::embedded_vendor_lut(),
            spindle_strategy: self.post_config().spindle_policy(),
            context: slots.context(&tc.dressups),
            modulation,
        };
        Some(self.envelope_memo.get(tc.id, input, |id| {
            self.toolpath_configs.iter().any(|held| held.id == id)
        }))
    }

    /// How many envelopes the memo built. A test reads it.
    pub fn envelope_builds(&self) -> u64 {
        self.envelope_memo.builds.load(Ordering::Relaxed)
    }

    /// How many envelopes the memo holds. A test reads it.
    pub fn envelopes_held(&self) -> usize {
        self.envelope_memo.lock().len()
    }
}
