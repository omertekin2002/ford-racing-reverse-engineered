//! The controller database (0x47bc30): bindings of known pads by DirectInput product.

use crate::device::{BUTTON, Guid};
use fr3_api::input::Action;

/// Names of the actions by number (0x5916b0).
pub const ACTION_NAMES: [&str; 22] = [
    "INVALID",
    "ACCELERATOR",
    "BRAKE",
    "CHANGE_VIEW",
    "GEAR_DOWN",
    "GEAR_UP",
    "HANDBRAKE",
    "LOOK_BEHIND",
    "STEER_LEFT",
    "STEER_RIGHT",
    "BOOST",
    "BACK",
    "CHEAT",
    "DOWN",
    "EXIT",
    "LEFT",
    "PAUSE",
    "RIGHT",
    "SELECT",
    "UP",
    "POV",
    "DEBUG_BORDER",
];

const AXIS_NAMES: [&str; 8] = [
    "XAXIS", "YAXIS", "ZAXIS", "X_RAXIS", "Y_RAXIS", "Z_RAXIS", "SLIDER1", "SLIDER2",
];

/// `CTRLLERS\ctrllers.cdb`, with the plugin `fr3addons.cdb`.
#[derive(Clone, Debug, Default)]
pub struct Database {
    /// Products with their lines (action name, control name) in file order.
    products: Vec<(Guid, Vec<(String, String)>)>,
}

impl Database {
    /// Reads the file. Lines that are neither BEGIN, END nor `<tab>ACTION:CONTROL` are skipped, `//` starts a comment.
    pub fn parse(text: &[u8]) -> Self {
        let text = String::from_utf8_lossy(text);
        let mut products: Vec<(Guid, Vec<(String, String)>)> = Vec::new();
        let mut inside = false;
        for line in text.lines() {
            let line = line.split("//").next().unwrap_or("");
            if let Some(id) = line.strip_prefix("BEGIN:") {
                products.push((product(id), Vec::new()));
                inside = true;
            } else if line.starts_with("END") {
                inside = false;
            } else if let Some((action, control)) = line.strip_prefix('\t').and_then(|l| l.split_once(':'))
                && let Some((_, lines)) = products.last_mut().filter(|_| inside)
            {
                let control = control.split_whitespace().next().unwrap_or("");
                lines.push((action.into(), control.into()));
            }
        }
        Self { products }
    }

    /// 0x47c310.
    pub fn knows(&self, product: &Guid) -> bool {
        self.lines(product).is_some()
    }

    /// The last block and in it the last line with a name count: the original puts both at the head of their lists.
    fn lines(&self, product: &Guid) -> Option<&[(String, String)]> {
        let (_, lines) = self.products.iter().rev().find(|p| p.0 == *product)?;
        Some(lines)
    }

    /// 0x47c120: control id and button number for an action. (For an axis the original leaves the number unset; here it is 0.)
    pub fn control(&self, product: &Guid, action: Action) -> Option<(i32, i32)> {
        let name = ACTION_NAMES.get(action as usize)?;
        let (_, control) = self.lines(product)?.iter().rev().find(|l| l.0 == *name)?;
        if let Some(number) = control.strip_prefix("BUTTON") {
            return Some((BUTTON, number.parse().ok()?));
        }
        let axis = AXIS_NAMES.iter().position(|n| n == control)?;
        Some((axis as i32, 0))
    }
}

/// `3003384911-0-0-0,0,80,73,68,86,73,68`: the parts of a GUID, the last eight bytes one by one.
fn product(text: &str) -> Guid {
    let mut parts = text.split(['-', ',']).map(|p| p.trim().parse::<u32>().unwrap_or(0));
    let mut next = || parts.next().unwrap_or(0);
    let mut g = [0; 16];
    g[..4].copy_from_slice(&next().to_le_bytes());
    g[4..6].copy_from_slice(&(next() as u16).to_le_bytes());
    g[6..8].copy_from_slice(&(next() as u16).to_le_bytes());
    g[8..].fill_with(|| next() as u8);
    g
}
