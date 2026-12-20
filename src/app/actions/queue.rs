//! Commands waiting their turn. An utterance becomes commands, each read
//! against the app as it is when its turn comes, so the commands after
//! "open" wait until the dataset has loaded and find its names; a dataset
//! that fails to load drops them (its failure is already a toast), as does
//! any action that fails. An action waiting for something being read
//! (coordinates, a plate's wells) stays first until it arrives. New utterances queue after those waiting.
//! The queue runs every frame whether or not the voice bar is open; each
//! item keeps its `Origin`, which decides what cancels it and how it reports.

use std::collections::VecDeque;

use super::phrases::{self, Parsed};
use super::resolve::Vocabulary;
use super::text::Segment;
use super::{AppAction, Failure, Outcome};
use crate::app::OctantApp;
use crate::i18n::Language;

/// A command not yet read, or what it was read into, not yet run, or an
/// action that waited for a read and runs again now that it settled.
enum Item {
    /// A command, with the number of the utterance it was said in.
    Command(Language, Segment, u64),
    Read(Parsed),
    Retry(AppAction),
    /// An action built elsewhere (a share link), never read as words.
    Action(AppAction),
}

/// Where queued commands came from: the voice bar (said or typed), dropped
/// when the bar closes, or a share link, replaced by the next link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Origin {
    /// Also an action dispatched outside the queue (tests).
    #[default]
    Voice,
    Link,
}

#[derive(Default)]
pub struct CommandQueue {
    waiting: VecDeque<(Origin, Item)>,
    /// The store a command opened and where that command came from, until
    /// it settles: a store that fails drops that origin's commands only.
    pub(super) opening: Option<(Origin, String)>,
    /// Where the action running came from.
    running: Origin,
    /// Origin of a `Plot` the queue ran that still waits for its block: the
    /// commands after it wait too, or its arrival would replace their colors.
    pub(super) plotting: Option<Origin>,
    /// Whether the first action waits for something being read.
    pub(super) reading: bool,
    /// Whether the action running waited for a read: it asks for nothing
    /// again, so a read that failed never loops.
    retrying: bool,
    /// The voice command being run, kept by the voice bar once one of its
    /// actions ran.
    pub(super) heard: Heard,
    /// The names commands find, and what they were read from.
    pub(super) vocab: Option<(VocabKey, Vocabulary)>,
}

/// The voice command being run: its number, its words and the number of
/// the utterance it was said in.
#[derive(Default)]
pub(super) struct Heard {
    pub number: u64,
    pub words: String,
    pub utterance: u64,
}

/// What a vocabulary was built from: the active dataset (its store and
/// metadata), the open datasets, the open plate's wells and the colormaps.
pub(super) type VocabKey = (String, u64, usize, usize, u64, u64);

impl CommandQueue {
    /// Where the action running came from.
    pub(super) fn running(&self) -> Origin {
        self.running
    }

    pub(super) fn retrying(&self) -> bool {
        self.retrying
    }

    /// Runs `actions` next, before the commands waiting, as the running
    /// action's: what it stands for runs first, and fails as it would.
    pub(super) fn run_next(&mut self, actions: Vec<AppAction>) {
        let origin = self.running;
        for action in actions.into_iter().rev() {
            self.waiting.push_front((origin, Item::Action(action)));
        }
    }

    pub(super) fn await_dataset(&mut self, store: &str) {
        self.opening = Some((self.running, store.to_string()));
    }

    /// Drops the commands waiting from `origin` (one failed, the voice bar
    /// closed, a new link), and the dataset they waited for.
    pub(super) fn drop_origin(&mut self, origin: Origin) {
        self.waiting.retain(|(o, _)| *o != origin);
        if self.opening.as_ref().is_some_and(|(o, _)| *o == origin) {
            self.opening = None;
        }
        if self.plotting == Some(origin) {
            self.plotting = None;
        }
        if self.waiting.is_empty() {
            self.reading = false;
        }
    }
}

impl OctantApp {
    /// Queues what `utterance` says and runs what can run now: what each
    /// did, or why one failed (tests; the app queues through `run_commands`).
    #[cfg(test)]
    pub fn run_utterance(&mut self, utterance: &str) -> Vec<Outcome> {
        self.queue_utterance(utterance, 0);
        self.resume_commands()
    }

    /// Queues the commands of utterance number `number`.
    pub(super) fn queue_utterance(&mut self, utterance: &str, number: u64) {
        let commands = phrases::commands(utterance, crate::i18n::language());
        let items = commands
            .into_iter()
            .map(|(lang, s)| (Origin::Voice, Item::Command(lang, s, number)));
        self.commands.waiting.extend(items);
    }

    /// Queues `actions` from `origin`, after what waits; a link replaces the
    /// link commands still waiting. They run from the next `run_commands`.
    pub fn queue_actions(&mut self, actions: Vec<AppAction>, origin: Origin) {
        if origin == Origin::Link {
            self.commands.drop_origin(Origin::Link);
        }
        let items = actions.into_iter().map(|a| (origin, Item::Action(a)));
        self.commands.waiting.extend(items);
    }

    /// Whether no command waits (tests, `--snapshot`).
    #[cfg(any(test, not(target_arch = "wasm32")))]
    pub(crate) fn commands_idle(&self) -> bool {
        self.commands.waiting.is_empty()
    }

    /// Runs the waiting commands until they are done, one fails, or one
    /// waits for a dataset or coordinates still loading (tests).
    #[cfg(test)]
    pub fn resume_commands(&mut self) -> Vec<Outcome> {
        self.resume().into_iter().map(|(_, o)| o).collect()
    }

    pub(super) fn resume(&mut self) -> Vec<(Origin, Outcome)> {
        let mut outcomes = Vec::new();
        while self.opened_dataset_settled()
            && !self.commands.waiting.is_empty()
            && self.reads_settled()
            && self.plot_settled()
        {
            let Some((origin, item)) = self.commands.waiting.pop_front() else {
                break;
            };
            let (action, retry) = match item {
                Item::Read(Parsed::Action(action)) | Item::Action(action) => (action, false),
                Item::Retry(action) => (action, true),
                Item::Read(Parsed::NotUnderstood(text)) => {
                    outcomes.push((origin, Err(Failure::NotUnderstood(text))));
                    self.commands.drop_origin(origin);
                    break;
                }
                Item::Command(lang, segment, utterance) => {
                    self.read_command(origin, lang, &segment, utterance);
                    continue;
                }
            };
            match self.run_action(origin, action, retry) {
                None => {}
                Some(Err(failure)) => {
                    outcomes.push((origin, Err(failure)));
                    self.commands.drop_origin(origin);
                    break;
                }
                Some(done) => outcomes.push((origin, done)),
            }
        }
        // Nothing left waits on a plot: one started by hand holds nothing.
        if self.commands.waiting.is_empty() {
            self.commands.plotting = None;
        }
        outcomes
    }

    /// Reads `segment` into what runs next, numbering it when said.
    fn read_command(&mut self, origin: Origin, lang: Language, segment: &Segment, utterance: u64) {
        if origin == Origin::Voice {
            self.commands.heard = Heard {
                number: self.commands.heard.number + 1,
                words: segment.text.trim().to_string(),
                utterance,
            };
        }
        let parsed = phrases::parse_command(lang, segment, self.vocabulary());
        for read in parsed.into_iter().rev() {
            self.commands.waiting.push_front((origin, Item::Read(read)));
        }
    }

    /// Runs `action`; `None` when it waits for a read, queued to run again.
    fn run_action(&mut self, origin: Origin, action: AppAction, retry: bool) -> Option<Outcome> {
        self.commands.retrying = retry;
        self.commands.running = origin;
        let plots = matches!(action, AppAction::Plot { .. });
        let levels = matches!(action, AppAction::SetLevel { .. });
        let outcome = self.dispatch(action.clone());
        self.commands.running = Origin::default();
        self.commands.retrying = false;
        // A SetLevel that plotted again holds the rest as a Plot does.
        let plotted = plots || (levels && self.new_plot_pending());
        if plotted && outcome.is_ok() {
            self.commands.plotting = Some(origin);
        }
        if let Err(Failure::Reading) = outcome {
            self.commands
                .waiting
                .push_front((origin, Item::Retry(action)));
            self.commands.reading = true;
            return None;
        }
        if origin == Origin::Voice && outcome.is_ok() {
            let Heard { number, words, .. } = &self.commands.heard;
            self.ui.voice.command_ran(*number, words, action);
        }
        Some(outcome)
    }
}

#[cfg(test)]
#[path = "queue_tests.rs"]
mod tests;
