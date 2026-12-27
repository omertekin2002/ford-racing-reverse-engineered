//! FILE.UI: loading and saving the career (`save-profile.md` 3, 0x4b34a0 .. 0x4b3bf0). The work itself is the
//! gameflow's: it shows one frame, reads or writes the file, waits 0.2 s and calls [`crate::Ui::file_done`].

use super::tree::{Callback, MODE_SHOW_AND_HIDE};
use super::{Buttons, Event, Handle, InputMode, Screen};
use crate::module::Module;
use crate::{FileAction, FileResult};
use fr3_api::sound::SoundEvent;

/// Modules 0xf .. 0x12.
#[derive(Debug, Default)]
pub struct FileScreen;

impl FileScreen {
    /// 0x4b3620: TITLE, SUBTITLE and BUTTON1.
    fn texts(h: &mut Handle, ids: [i32; 3]) {
        for (id, text) in ["TITLE", "SUBTITLE", "BUTTON1"].into_iter().zip(ids) {
            let o = h.tree.get(id);
            h.tree.set_text_id(o, text);
        }
    }

    /// A race waits behind the page: its sounds are paused already.
    fn paused(h: &Handle) -> bool {
        h.cx.world.is_some_and(|w| w.session.paused != 0)
    }

    fn saves(module: Module) -> bool {
        matches!(module, Module::FileAutosave | Module::FileSave)
    }

    /// 0x4b3710. While it saves no input counts (0x4b3bf0).
    fn run(h: &mut Handle) {
        let save = Self::saves(h.module);
        if save {
            h.ctl.input = InputMode::Ignored;
        }
        let title = if save { 0x2d7 } else { 0x2d3 };
        Self::texts(h, [title, 0, 0x2c0]);
        h.file_action(if save { FileAction::Save } else { FileAction::Load });
    }
}

impl Screen for FileScreen {
    fn file(&self) -> &'static str {
        "UI/FILE.UI"
    }

    fn load(&mut self, h: &mut Handle) {
        let root = h.tree.root();
        h.tree[root].activate_mode = MODE_SHOW_AND_HIDE;
        let button = h.tree.get("BUTTON1");
        h.tree[button].on_activate = Callback::Screen;
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        match event {
            Event::Show => {
                if !Self::paused(h) {
                    h.sounds
                        .extend([SoundEvent::PauseAll, SoundEvent::ResumeInterface, SoundEvent::Mix]);
                }
                let button = h.tree.get("BUTTON1");
                self.set_focus(button, h);
                Self::run(h);
            }
            Event::Hide => {
                if h.message_open() {
                    self.close_message(h);
                }
                if !Self::paused(h) {
                    h.sounds.extend([SoundEvent::ResumeAll, SoundEvent::Mix]);
                }
            }
            Event::Activate(_) => Self::run(h),
            // only the load at the start goes on without a file
            Event::FileDone(FileResult::NoFile) if h.module == Module::FileLoad => {}
            Event::FileDone(FileResult::Failed) => {
                // the original cannot fail to save on a PC; the box needs its button here
                h.ctl.input = InputMode::Menu;
                let (text, title) = if Self::saves(h.module) {
                    (0x2d5, 0x2d7)
                } else {
                    (0x2d4, 0x2d3)
                };
                let [text, title] = [text, title].map(|id| h.tree.texts.get(id).to_owned());
                h.open_message(&text, Buttons::One, true);
                h.message_title(&title);
                Self::texts(h, [0; 3]);
            }
            Event::FileDone(result) => {
                // 0x4b3aa0: there is nothing left that a next autosave would have to write
                if result == FileResult::Done && Self::saves(h.module) {
                    h.cx.career.changed = false;
                }
                h.done();
            }
            Event::Message(_) => {
                self.close_message(h);
                h.done();
            }
            _ => {}
        }
    }
}
