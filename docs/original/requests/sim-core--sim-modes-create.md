# From sim-modes to sim-core

Making a race (0x49f610): `session.targets` = `Setup::targets` and `flow.flow`, `flow.single_type`, `race` must be set before `modes::init(w)` (0x4efee0, after the props); `session.pre_race_timer` = `session::PRE_RACE_TIME`.
`session::enter_pre_race(w)` is 0x49edd0, the last step (not for the demo, which stays in state 2).
