//! What the commands that ran did, told: voice commands in the voice bar
//! (its line and the answer for its speaker, `spoken.rs`; an answer's
//! detail as a toast, the Variables panel opened for what the dataset
//! holds), what the prompt adds after a voice failure, and every
//! failure as a toast.

use super::queue::Origin;
use super::{Done, Failure};
use super::{answer, spoken};
use crate::app::{OctantApp, PromptMore};
use crate::data::notice::Severity;
use crate::ui::panel_layout::Panel;

impl OctantApp {
    /// Runs the commands waiting, every frame, and the voice bar's finished
    /// utterances while it is open (closing it drops the voice commands
    /// waiting). What voice commands did is shown in the bar (with an
    /// answer's detail as a toast, and the Variables panel opened for what
    /// the dataset holds); link commands show only their failures; why one
    /// failed is a toast.
    pub(crate) fn run_commands(&mut self) {
        // Panels the commands open or close leave focus in the command field.
        let panels_before = self.ui.layout.panel_focus.len();
        if self.ui.voice.is_open() {
            for (number, utterance) in self.ui.voice.take_utterances() {
                self.queue_utterance(&utterance, number);
            }
        } else {
            // What waited for the bar never runs: it would meet another state.
            self.commands.drop_origin(Origin::Voice);
        }
        for (origin, outcome) in self.resume() {
            match (origin, outcome) {
                (Origin::Link, Ok(_)) => {}
                (Origin::Voice, Ok(done)) => {
                    self.ui.voice.prompt_more(PromptMore::default());
                    self.show_done(&done);
                }
                (Origin::Voice, Err(Failure::NotUnderstood(text))) => {
                    self.ui.voice.prompt_more(PromptMore {
                        every_verb: true,
                        names: Vec::new(),
                    });
                    let line = answer::not_understood_line(&text);
                    let utterance = self.commands.heard.utterance;
                    self.ui.voice.not_understood(line, utterance);
                }
                (origin, Err(failure)) => {
                    if let (Origin::Voice, Failure::NotFound { closest, .. }) = (origin, &failure) {
                        self.ui.voice.prompt_more(PromptMore {
                            every_verb: false,
                            names: closest.clone(),
                        });
                    }
                    if let Some(notice) = answer::failure_notice(&failure) {
                        self.push_notice(notice);
                    }
                }
            }
        }
        if self.ui.voice.is_open() {
            self.ui.layout.panel_focus.truncate(panels_before);
        }
    }

    fn show_done(&mut self, done: &Done) {
        self.ui.voice.answered(spoken::answer(done));
        let line = answer::done_text(done);
        if let Some(detail) = answer::done_detail(done) {
            self.notify(Severity::Info, &line, detail);
        }
        if matches!(done, Done::DatasetShown { .. } | Done::Searching { .. }) {
            self.set_panel_open(Panel::Variables, true);
        }
        self.ui.voice.set_last_action(line);
    }
}
