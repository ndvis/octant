//! The commands that ran (`ran`, from the app), and what is heard: shown
//! are only the previous command that ran, muted, and the current utterance
//! (its partial text while under way, else its final text, or the
//! unknown-command message in its place), in full color. One line, which once too long glides
//! left as words come (and back as a partial is revised shorter) so the
//! newest stay in view, the oldest fading out at the left edge.

use std::collections::VecDeque;

use crate::app::AppAction;
use crate::data::notice::{Severity, report};
use crate::i18n::{PlaybackKey, tr};
use crate::voice::stt::SttEvent;

/// Commands that ran kept.
const KEEP_COMMANDS: usize = 20;
/// Seconds the line takes to glide to a new place.
const GLIDE: f32 = 0.35;
/// Width of the fade at the left edge.
const FADE: f32 = 56.0;
/// Strips the fade is drawn in, eased between.
const FADE_STEPS: usize = 8;
/// Share of the line the last command's action may take.
const ACTION_SHARE: f32 = 0.4;

/// A voice command that ran: the app's number for it, its words and the
/// actions it ran.
#[derive(Debug, PartialEq)]
pub(super) struct Ran {
    number: u64,
    pub(super) words: String,
    pub(super) actions: Vec<AppAction>,
}

#[derive(Default)]
pub(super) struct Transcript {
    /// Commands that ran, oldest first, at most [`KEEP_COMMANDS`].
    pub(super) commands: VecDeque<Ran>,
    /// The last command that ran when the current utterance began.
    previous: Option<String>,
    /// The current utterance's final text, once it has one.
    heard: String,
    /// Final texts taken so far: the number of the one in `heard`.
    finals: u64,
    partial: String,
    /// While the provider gets ready: the download's share done, or `None`
    /// while loading.
    preparing: Option<Option<f32>>,
    /// Bumped when an utterance begins or the text is cleared, so the line takes its new
    /// place at once instead of gliding there.
    jumps: u32,
    /// What the last command did, shown beside the text.
    pub(super) action: String,
}

impl Transcript {
    /// Clears the text shown; the commands that ran and the provider's
    /// state stay.
    pub(super) fn clear(&mut self) {
        self.previous = None;
        self.heard.clear();
        self.partial.clear();
        self.action.clear();
        self.jumps += 1;
    }

    /// The provider was dropped: nothing gets ready any more.
    pub(super) fn provider_dropped(&mut self) {
        self.preparing = None;
    }

    pub(super) fn is_preparing(&self) -> bool {
        self.preparing.is_some()
    }

    /// Takes `event`; true when the provider failed while getting ready, so
    /// it has stopped and listening again needs a new one.
    pub(super) fn apply(&mut self, event: SttEvent) -> bool {
        match event {
            SttEvent::Preparing(done) => self.preparing = Some(done),
            SttEvent::Ready => self.preparing = None,
            SttEvent::Partial(text) => {
                self.begin();
                self.partial = text;
            }
            SttEvent::Final(text) => {
                self.begin();
                self.finals += 1;
                self.heard = text;
                self.partial.clear();
            }
            SttEvent::Failed(e) => {
                report(Severity::Error, tr(PlaybackKey::VoiceSttFailed), e);
                return self.preparing.take().is_some();
            }
        }
        false
    }

    /// A new utterance begins (its first text, partial or final): the last
    /// command that ran becomes the previous one shown.
    fn begin(&mut self) {
        if self.partial.is_empty() {
            self.previous = self.commands.back().map(|r| r.words.clone());
            self.heard.clear();
            self.jumps += 1;
        }
    }

    /// The number of the last final text.
    pub(super) fn finals(&self) -> u64 {
        self.finals
    }

    /// Utterance `utterance` was not understood: `line` says so in its
    /// place while it is the one shown; read late (after a dataset loaded),
    /// a newer one is shown, so `line` goes beside it as the action.
    pub(super) fn not_understood(&mut self, line: String, utterance: u64) {
        if utterance == self.finals {
            self.heard = line;
            self.action.clear();
        } else {
            self.action = line;
        }
    }

    /// Voice command `number`, said as `words`, ran `action`.
    pub(super) fn ran(&mut self, number: u64, words: &str, action: AppAction) {
        match self.commands.back_mut() {
            Some(last) if last.number == number => last.actions.push(action),
            _ => {
                if self.commands.len() == KEEP_COMMANDS {
                    self.commands.pop_front();
                }
                self.commands.push_back(Ran {
                    number,
                    words: words.to_string(),
                    actions: vec![action],
                });
            }
        }
    }

    /// The previous command that ran and the current utterance.
    pub(super) fn shown(&self) -> (Option<&str>, Option<&str>) {
        let current = [&self.partial, &self.heard]
            .into_iter()
            .find(|t| !t.is_empty())
            .map(String::as_str);
        (self.previous.as_deref(), current)
    }

    /// What the last command did, at the right of the line.
    pub(super) fn show_action(&self, ui: &mut egui::Ui) {
        if !self.action.is_empty() {
            let text = egui::RichText::new(&self.action).strong();
            // Cut long names rather than the words heard.
            let width = ui.available_width() * ACTION_SHARE;
            ui.scope(|ui| {
                ui.set_max_width(width);
                ui.add(egui::Label::new(text).truncate());
            });
        }
    }

    /// Draws the text in `rect`; while there is none, the provider getting
    /// ready, else `placeholder`.
    pub(super) fn show(&self, ui: &egui::Ui, rect: egui::Rect, placeholder: &str) {
        let mut buf = [0u8; 128];
        let galley = ui
            .painter()
            .layout_job(self.line(ui, placeholder, &mut buf));
        let overflow = (galley.size().x - rect.width()).max(0.0);
        let id = ui.scope_id().with(("voice_transcript", self.jumps));
        let scroll = ui.ctx().animate_value_with_time(id, overflow, GLIDE);
        let pos = egui::pos2(
            rect.left() - scroll,
            rect.center().y - galley.size().y * 0.5,
        );
        let painter = ui.painter().with_clip_rect(rect);
        painter.galley(pos, galley, ui.visuals().weak_text_color());
        if scroll > 0.5 {
            // Fade in as the line starts to scroll, not all at once.
            let width = FADE.min(scroll).min(rect.width() * 0.5);
            fade_left(&painter, rect, width, ui.visuals().panel_fill);
        }
    }

    /// The line to draw: the previous command muted and the current one in
    /// full color, or a note while there are none (formatted into `buf`).
    fn line(&self, ui: &egui::Ui, placeholder: &str, buf: &mut [u8]) -> egui::text::LayoutJob {
        let visuals = ui.visuals();
        let font = egui::TextStyle::Body.resolve(ui.style());
        let weak = visuals.weak_text_color();
        let format = |color| egui::TextFormat::simple(font.clone(), color);
        let mut job = egui::text::LayoutJob::default();
        let (previous, current) = self.shown();
        let Some(current) = current else {
            let note = match self.preparing {
                Some(Some(done)) => {
                    let percent = (done * 100.0).round() as u32;
                    crate::i18n::fill(buf, tr(PlaybackKey::VoiceDownloading), &[&percent])
                }
                Some(None) => tr(PlaybackKey::VoiceLoading),
                None => placeholder,
            };
            job.append(note, 0.0, format(weak));
            return job;
        };
        let gap = match previous {
            Some(previous) => {
                job.append(previous, 0.0, format(weak));
                font.size
            }
            None => 0.0,
        };
        job.append(current, gap, format(visuals.strong_text_color()));
        job
    }
}

/// Covers the left `width` of `rect` with `ground`, opaque at the edge and
/// clear on the inside, eased so the text fades out without a visible line.
fn fade_left(painter: &egui::Painter, rect: egui::Rect, width: f32, ground: egui::Color32) {
    let mut mesh = egui::Mesh::default();
    for i in 0..=FADE_STEPS {
        let t = i as f32 / FADE_STEPS as f32;
        let x = rect.left() + width * t;
        let cover = ground.gamma_multiply(1.0 - t * t * (3.0 - 2.0 * t));
        mesh.colored_vertex(egui::pos2(x, rect.top()), cover);
        mesh.colored_vertex(egui::pos2(x, rect.bottom()), cover);
    }
    for i in 0..FADE_STEPS as u32 {
        let k = i * 2;
        mesh.add_triangle(k, k + 1, k + 2);
        mesh.add_triangle(k + 1, k + 3, k + 2);
    }
    painter.add(mesh);
}

#[cfg(test)]
#[path = "transcript_tests.rs"]
mod tests;
