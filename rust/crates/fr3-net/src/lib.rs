//! The network game of the original (`multiplayer.md` 8), wire compatible with it: 2 to 6 computers over UDP, one of them the host.
//!
//! | module | original | part |
//! |---|---|---|
//! | [`wire`] | net.c | datagrams |
//! | [`socket`] | netsys.c | UDP |
//! | [`machine`] | netmac.c | one other computer: 32 datagrams under way, order, resending |
//! | [`session`] | net.c, netses.c | who is in the session, messages 1 to 15 of the network layer, time-outs |
//! | [`search`] | netmat.c | LAN SEARCH |
//! | [`game`] | appnet.c, netmem.c | the members, the messages of the game, lobby, start and end of a race |
//! | [`garage`] | | what the game asks the profile: which cars a member may have |
//!
//! The rules of the race and the cars of the others are in `fr3_sim::multiplayer`, the screens in `fr3_ui::screens::network`.
//!
//! # Use
//! One [`Game`] for the whole program. In each pass of the main loop, in the order of 0x49a530: [`Game::network_update`] first of all, then input and menus, then
//! [`Game::update`] with the race if one is loaded, then the ticks, then [`Game::after_ticks`]. A pass that only follows a load (0x5917bc) leaves out all but
//! [`Game::network_update`]. While something is loaded nothing runs, as in the original; after 20 s without a sign the others give this computer up.
//! [`Command`]s are for the gameflow.

pub mod game;
pub mod garage;
pub mod machine;
pub mod search;
pub mod session;
pub mod socket;
pub mod wire;

pub use game::{Command, Game, Member, status};
pub use garage::Garage;
pub use search::{Found, Search};
pub use session::{Attributes, Offer, State, attribute};
pub use socket::{GAME_PORT, Network, SEARCH_PORT, Socket, Udp};
