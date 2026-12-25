//! CRED.UI, the credits (0x4afc60 .. 0x4b08d0, `ui-front.md` 7.2).

use crate::engine::tree::MODE_SHOW_AND_HIDE;
use crate::engine::{Animation, Callback, Channel, Event, Handle, Screen, colours};
use fr3_api::sound::UiSound;
use fr3_base::r;

/// One line of the list.
#[derive(Clone, Copy, Debug)]
enum Line {
    /// Text id, in the big font.
    Company(i32),
    /// Text id.
    Heading(i32),
    Name(&'static str),
    Blank,
}

use Line::{Blank, Company, Heading, Name};

/// The list as the code makes it.
const LINES: &[Line] = &[
    Company(0x16f),
    Blank,
    Heading(0x16b),
    Name("Kevin Bezant"),
    Name("Steve Hart"),
    Blank,
    Heading(0x162),
    Name("Terry Watts"),
    Blank,
    Heading(0x160),
    Name("James Morris"),
    Name("Mika Valimaa"),
    Name("Simon Davies"),
    Name("Gavin Clark"),
    Name("Steven Crow"),
    Name("Marco Segers"),
    Name("Paul Amesbury"),
    Name("Andy Debus"),
    Name("Kam Chana"),
    Name("Matt Nightingale"),
    Name("Dan Zelcs"),
    Name("Rick Nath"),
    Blank,
    Heading(0x16c),
    Name("Todd Gibbs"),
    Name("Dave Proctor"),
    Name("Dave Lomas"),
    Name("Jeff Sheard"),
    Name("Graham Blackwood"),
    Name("Dan Clarke"),
    Name("Mark Petty"),
    Name("Ioannis Venetsanopoulos"),
    Name("Konstantinos Patarisis"),
    Name("Jason Turner"),
    Blank,
    Heading(0x168),
    Name("Lisa Hill"),
    Blank,
    Heading(0x161),
    Name("Alive Interactive"),
    Blank,
    Heading(0x57c),
    Name("Gavin Clark"),
    Name("Richard Hughes"),
    Blank,
    Heading(0x574),
    Name("Muddy Funkers"),
    Name("Paul Stroud"),
    Name("Tim Follin"),
    Blank,
    Heading(0x575),
    Name("Sam Toms"),
    Name("Richard Jacques"),
    Name("Greg Hill - Soundwave Concepts"),
    Blank,
    Heading(0x576),
    Name("Phillip Morris - Allinthegame Ltd"),
    Blank,
    Heading(0x577),
    Name("Tina Stewart"),
    Name("Steffan Boje"),
    Blank,
    Heading(0x578),
    Name("Aletta Lohmeyer"),
    Blank,
    Company(0x165),
    Blank,
    Heading(0x579),
    Name("Simon Prytherch"),
    Blank,
    Heading(0x57a),
    Name("Steve Metcalf"),
    Blank,
    Heading(0x57b),
    Name("Dave Cleaveley"),
    Blank,
    Heading(0x57d),
    Name("Steve Frazer"),
    Blank,
    Heading(0x57e),
    Name("Mark Jones"),
    Blank,
    Heading(0x57f),
    Name("Olivier Banal"),
    Name("Philip Octave"),
    Name("Ryan Kalis"),
    Name("Darren T Bennett"),
    Blank,
    Heading(0x580),
    Name("Dr Dave Pringle"),
    Blank,
    Heading(0x581),
    Name("Roger Cheung"),
    Blank,
    Heading(0x166),
    Name("Mark Cook"),
    Name("Paul Benjamin"),
    Name("Doug Johns"),
    Blank,
    Heading(0x16b),
    Name("A J Bond"),
    Blank,
    Heading(0x582),
    Name("Jayshree Mistry"),
    Name("Tom Hodge"),
    Name("Rob Cubbon"),
    Blank,
    Heading(0x17c),
    Name("Jimmy Lamorticelli"),
    Name("Tricia Gray"),
    Name("Tadasu Hasegawa"),
    Name("Yuko Hayashi"),
    Blank,
    Heading(0x17b),
    Name("Philipe Dao"),
    Name("Stephanie Mueller"),
    Name("Mark Wardenga"),
    Name("Laura Maestri"),
    Name("Alison Ryan"),
    Blank,
    Heading(0x174),
    Name("The Beanstalk Group"),
    Name("Mark Klocek"),
    Blank,
];

/// Seconds for the way of one screen height.
const PACE: f32 = 15.0;

/// Module 0x31.
#[derive(Debug, Default)]
pub struct Credits;

impl Screen for Credits {
    fn file(&self) -> &'static str {
        "UI/CRED.UI"
    }

    fn load(&mut self, h: &mut Handle) {
        let root = h.tree.root();
        h.tree[root].activate_mode = MODE_SHOW_AND_HIDE;
        h.show_plain(true);
    }

    fn event(&mut self, event: Event, h: &mut Handle) {
        let list = h.tree.get("LISTBOX");
        match event {
            // 0x4afcb0
            Event::Show => {
                let button = h.tree.get("BUTTON1");
                h.tree[button].on_activate = Callback::Screen;
                self.set_focus(button, h);
                let t = &mut *h.tree;
                t.clock_mut(list, Channel::Position).animation = Animation::Loop;
                t.list_clear(list);
                t.set_y(list, 0.0);
                let mut last = None;
                for line in LINES {
                    let texts = t.texts.clone();
                    let (text, font) = match *line {
                        Company(id) => (texts.get(id), 3),
                        Heading(id) => (texts.get(id), 2),
                        Name(name) => (name, 2),
                        Blank => ("", 2),
                    };
                    last = Some(t.list_add(list, text, 0, font, colours::TEXT));
                }
                let last = last.expect("the list is not empty");
                let end = (r(t.size(last)[1]) + t.position(last)[1]).s();
                let height = (r(end) / t.size(t.root())[1]).s();
                // from the lower edge until the last line is gone
                t.set_y_start(list, 1.0);
                t.set_y_end(list, (-r(height)).s());
                t.set_length(list, (r(height) * PACE).s());
                t.restart(list);
            }
            Event::Hide => h.tree.list_clear(list),
            // 0x4b08c0
            Event::Activate(o) => {
                h.tree.release(o);
                h.ctl.accept_sound = Some(UiSound::Locked);
            }
            _ => {}
        }
    }
}
